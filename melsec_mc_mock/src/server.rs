use std::sync::Arc;
use tokio::sync::RwLock;

use crate::device_map::{DeviceMap, Word};

// Simple HTTP admin API (minimal, no external HTTP framework) for state injection
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Clone)]
pub struct MockServer {
    pub store: Arc<RwLock<DeviceMap>>,
}

impl MockServer {
    pub fn new() -> Self {
        Self { store: Arc::new(RwLock::new(DeviceMap::new())) }
    }

    /// Programmatic helpers for tests and programmatic control
    pub async fn set_words(&self, key: &str, addr: usize, words: &[Word]) {
        let mut store = self.store.write().await;
        store.set_words(key, addr, words);
    }

    pub async fn get_words(&self, key: &str, addr: usize, count: usize) -> Vec<Word> {
        let store = self.store.read().await;
        store.get_words(key, addr, count)
    }

    /// Start a TCP listener which accepts MC frames, parses them using the
    /// real `melsec_mc` parsers, performs simple read/write operations against
    /// the in-memory `DeviceMap` and responds with protocol-correct frames.
    pub async fn run_listener(self, bind: &str) -> anyhow::Result<()> {
        tracing::info!(%bind, "mock server binding");
        if melsec_mc::command_registry::CommandRegistry::global().is_none() {
            if let Err(e) = melsec_mc::command_registry::CommandRegistry::load_and_set_global_from_src() {
                tracing::warn!(%e, "failed to load command registry from src; proceeding without it");
            }
        }
        let listener = tokio::net::TcpListener::bind(bind).await?;
        self.run_listener_on(listener).await
    }

    /// Run the listener accept loop using an already-bound TcpListener.
    pub async fn run_listener_on(self, listener: tokio::net::TcpListener) -> anyhow::Result<()> {
        loop {
            let (socket, peer) = listener.accept().await?;
            let store = self.store.clone();
            tokio::spawn(async move {
                tracing::info!(%peer, "accepted connection");
                let mut read_buf = vec![0u8; 4096];
                let mut acc: Vec<u8> = Vec::new();
                loop {
                    if let Err(e) = socket.readable().await {
                        tracing::error!(%e, %peer, "socket readable wait failed");
                        break;
                    }
                    match socket.try_read(&mut read_buf) {
                        Ok(0) => {
                            tracing::info!(%peer, "connection closed");
                            break;
                        }
                        Ok(n) => {
                            acc.extend_from_slice(&read_buf[..n]);
                            loop {
                                match melsec_mc::mc_frame::detect_frame(&acc) {
                                    Ok(Some((frame_len, _header_len, _serial_opt))) => {
                                        if acc.len() < frame_len {
                                            break;
                                        }
                                        let frame = acc.drain(..frame_len).collect::<Vec<u8>>();
                                        let req = match melsec_mc::response::parse_mc_payload(&frame) {
                                            Ok(r) => r,
                                            Err(e) => {
                                                tracing::error!(%e, "failed parse incoming MC payload");
                                                continue;
                                            }
                                        };
                                        let resp_data = match crate::handler::handle_request_and_apply_store(&store, &req).await {
                                            Ok(d) => d,
                                            Err(e) => {
                                                tracing::error!(%e, "request handling failed");
                                                vec![]
                                            }
                                        };
                                        let mut out: Vec<u8> = Vec::new();
                                        // Build MC4E response if serial present, otherwise MC3E-style
                                        if req.serial_number.is_some() {
                                            out.extend_from_slice(&melsec_mc::mc_define::MC_SUBHEADER_RESPONSE);
                                            let serial = req.serial_number.unwrap_or(0);
                                            out.extend_from_slice(&serial.to_le_bytes());
                                            out.extend_from_slice(&0u16.to_le_bytes());
                                            out.extend_from_slice(&req.access_route);
                                            let data_len = u16::try_from(resp_data.len() + 2).unwrap_or(2);
                                            out.extend_from_slice(&data_len.to_le_bytes());
                                            out.extend_from_slice(&0u16.to_le_bytes());
                                            out.extend_from_slice(&resp_data);
                                        } else {
                                            // MC3E-style response: subheader 0xD0 0x00, then access_route (5 bytes) + data_len + end_code + data
                                            out.extend_from_slice(&[0xD0u8, 0x00u8]);
                                            out.extend_from_slice(&req.access_route);
                                            let data_len = u16::try_from(resp_data.len() + 2).unwrap_or(2);
                                            out.extend_from_slice(&data_len.to_le_bytes());
                                            out.extend_from_slice(&0u16.to_le_bytes());
                                            out.extend_from_slice(&resp_data);
                                        }
                                        if let Err(e) = socket.writable().await.map_err(|e| anyhow::anyhow!(e)).and_then(|_| {
                                            match socket.try_write(&out) {
                                                Ok(_) => Ok(()),
                                                Err(e) => Err(anyhow::anyhow!(e)),
                                            }
                                        }) {
                                            tracing::error!(%e, "failed to write response to socket");
                                            break;
                                        }
                                    }
                                    Ok(None) => break,
                                    Err(e) => { tracing::error!(%e, "detect_frame error"); break; }
                                }
                            }
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                        Err(e) => { tracing::error!(%e, "read error"); break; }
                    }
                }
            });
        }
    }

    /// Start a small HTTP admin API to inject/read/clear DeviceMap state.
    ///
    /// Endpoints:
    /// - POST /api/sets  { key, addr, words: [u16...] }
    /// - GET  /api/gets?key=...&addr=...&count=...
    /// - POST /api/clear
    pub async fn run_admin(&self, bind: &str) -> anyhow::Result<()> {
        tracing::info!(%bind, "admin HTTP binding");
        let addr = bind.parse::<std::net::SocketAddr>()?;

        let listener = tokio::net::TcpListener::bind(addr).await?;
        loop {
            let (mut socket, peer) = listener.accept().await?;
            let store = self.store.clone();
            tokio::spawn(async move {
                tracing::info!(%peer, "admin connection");
                let mut total: Vec<u8> = Vec::new();
                let mut tmp = [0u8; 1024];
                // read until headers are complete
                loop {
                    match socket.read(&mut tmp).await {
                        Ok(0) => return,
                        Ok(n) => {
                            total.extend_from_slice(&tmp[..n]);
                            if total.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                            // continue reading
                            if total.len() > 16 * 1024 {
                                // header too large
                                return;
                            }
                        }
                        Err(_) => return,
                    }
                }

                // split headers and body (if any already read)
                let split_at = total
                    .windows(4)
                    .position(|w| w == b"\r\n\r\n")
                    .map(|p| p + 4)
                    .unwrap_or(total.len());
                let headers = &total[..split_at];
                let mut body = total[split_at..].to_vec();

                // parse request-line
                let headers_str = match std::str::from_utf8(headers) {
                    Ok(s) => s,
                    Err(_) => return,
                };
                let mut lines = headers_str.split("\r\n");
                let req_line = match lines.next() {
                    Some(l) => l,
                    None => return,
                };
                let mut parts = req_line.split_whitespace();
                let method = parts.next().unwrap_or("");
                let path = parts.next().unwrap_or("");

                // parse content-length if present and read remaining body
                let mut content_length: usize = 0;
                for l in lines {
                    if l.to_lowercase().starts_with("content-length:") {
                        if let Some(v) = l.split(':').nth(1) {
                            if let Ok(n) = v.trim().parse::<usize>() {
                                content_length = n;
                            }
                        }
                    }
                }
                while body.len() < content_length {
                    match socket.read(&mut tmp).await {
                        Ok(0) => break,
                        Ok(n) => body.extend_from_slice(&tmp[..n]),
                        Err(_) => break,
                    }
                }

                // route handling
                if method == "POST" && path == "/api/clear" {
                    let mut s = store.write().await;
                    s.clear();
                    let resp = b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n";
                    let _ = socket.write_all(resp).await;
                    return;
                }

                if method == "POST" && path == "/api/sets" {
                    // parse JSON body
                    if let Ok(req) = serde_json::from_slice::<serde_json::Value>(&body) {
                        if let (Some(key), Some(addr_v), Some(words_v)) = (
                            req.get("key").and_then(|v| v.as_str()),
                            req.get("addr").and_then(|v| v.as_u64()),
                            req.get("words").and_then(|v| v.as_array()),
                        ) {
                            let addr_us = addr_v as usize;
                            let mut words: Vec<u16> = Vec::new();
                            for it in words_v.iter() {
                                if let Some(n) = it.as_u64() {
                                    words.push(n as u16);
                                }
                            }
                            let mut s = store.write().await;
                            s.set_words(key, addr_us, &words);
                            let resp = b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n";
                            let _ = socket.write_all(resp).await;
                            return;
                        }
                    }
                    // bad request
                    let resp = b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n";
                    let _ = socket.write_all(resp).await;
                    return;
                }

                if method == "GET" && path.starts_with("/api/gets") {
                    // parse query string
                    let query = path.splitn(2, '?').nth(1).unwrap_or("");
                    let mut params: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
                    for p in query.split('&') {
                        if p.is_empty() { continue; }
                        let mut kv = p.splitn(2, '=');
                        if let (Some(k), Some(v)) = (kv.next(), kv.next()) {
                            params.insert(k, v);
                        }
                    }
                    if let (Some(&key), Some(&addr_s), Some(&count_s)) = (params.get("key"), params.get("addr"), params.get("count")) {
                        if let (Ok(addr), Ok(count)) = (addr_s.parse::<usize>(), count_s.parse::<usize>()) {
                            let out = store.read().await.get_words(key, addr, count);
                            if let Ok(body_bytes) = serde_json::to_vec(&out) {
                                let header = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", body_bytes.len());
                                let _ = socket.write_all(header.as_bytes()).await;
                                let _ = socket.write_all(&body_bytes).await;
                                return;
                            }
                        }
                    }
                    let resp = b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n";
                    let _ = socket.write_all(resp).await;
                    return;
                }

                // not found
                let resp = b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n";
                let _ = socket.write_all(resp).await;
            });
        }
    }
}
