use std::sync::Arc;
use tokio::sync::RwLock;

use crate::device_map::{DeviceMap, Word};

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
                                        out.extend_from_slice(&melsec_mc::mc_define::MC_SUBHEADER_RESPONSE);
                                        let serial = req.serial_number.unwrap_or(0);
                                        out.extend_from_slice(&serial.to_le_bytes());
                                        out.extend_from_slice(&0u16.to_le_bytes());
                                        out.extend_from_slice(&req.access_route);
                                        let data_len = u16::try_from(resp_data.len() + 2).unwrap_or(2);
                                        out.extend_from_slice(&data_len.to_le_bytes());
                                        out.extend_from_slice(&0u16.to_le_bytes());
                                        out.extend_from_slice(&resp_data);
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
}
