use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{lookup_host, TcpStream, UdpSocket};
use tokio::time::timeout as tokio_timeout;

use crate::error::MelsecError;

fn hex_dump(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02X}", x)).collect::<Vec<_>>().join(" ")
}

/// Async: Send `payload` to `addr` (TCP) and read the response.
/// `addr` is a string like "host:port". `timeout` is an optional duration for read/write.
/// Returns the raw response bytes (as received from the socket).
pub async fn send_and_recv_tcp(addr: &str, payload: &[u8], timeout: Option<Duration>) -> Result<Vec<u8>, MelsecError> {
    let mut last_err: Option<String> = None;

    // resolve addresses asynchronously
    let addrs = lookup_host(addr).await.map_err(|e| MelsecError::Protocol(format!("bad address {}: {}", addr, e)))?;

    // determine expected serial number from outgoing payload (bytes 2..3 little-endian)
    let expected_serial = if payload.len() >= 4 { u16::from_le_bytes([payload[2], payload[3]]) } else { 0 };

    // try each resolved address
    for remote in addrs {
        // try to connect with a short connect timeout
        let connect_res = tokio_timeout(Duration::from_secs(3), TcpStream::connect(remote)).await;
        let stream = match connect_res {
            Ok(Ok(s)) => s,
            Ok(Err(e)) => { last_err = Some(e.to_string()); continue; }
            Err(e) => { last_err = Some(e.to_string()); continue; }
        };

        let mut stream = stream;

        // write payload (apply optional timeout)
        if let Some(dur) = timeout {
            if let Err(e) = tokio_timeout(dur, stream.write_all(payload)).await {
                let dump_env = std::env::var("MELSEC_DUMP_ON_ERROR").unwrap_or_default();
                if dump_env == "1" {
                    eprintln!("[MC TCP ERROR] write timeout to {} payload={}", addr, hex_dump(payload));
                }
                last_err = Some(e.to_string());
                continue;
            }
        } else if let Err(e) = stream.write_all(payload).await {
            let dump_env = std::env::var("MELSEC_DUMP_ON_ERROR").unwrap_or_default();
            if dump_env == "1" {
                eprintln!("[MC TCP ERROR] write error to {} payload={}", addr, hex_dump(payload));
            }
            last_err = Some(e.to_string());
            continue;
        }

        let mut buf: Vec<u8> = Vec::new();
        const MAX_FRAME_LEN: usize = 65535;
        let mut tmp = [0u8; 4096];

        loop {
            // read with optional timeout
            let nres: Result<usize, std::io::Error> = if let Some(dur) = timeout {
                match tokio_timeout(dur, stream.read(&mut tmp)).await {
                    Ok(Ok(n)) => Ok(n),
                    Ok(Err(e)) => Err(e),
                    Err(_) => Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "timeout")),
                }
            } else {
                match stream.read(&mut tmp).await {
                    Ok(n) => Ok(n),
                    Err(e) => Err(e),
                }
            };

            match nres {
                Ok(0) => break, // remote closed
                Ok(n) => {
                    buf.extend_from_slice(&tmp[..n]);
                    // try parse complete frames
                    loop {
                        if buf.len() < 13 { break; }
                        let data_len = u16::from_le_bytes([buf[11], buf[12]]) as usize;
                        let header_len = 15usize;
                        if data_len < 2 {
                            let dump_env = std::env::var("MELSEC_DUMP_ON_ERROR").unwrap_or_default();
                            if dump_env == "1" {
                                eprintln!("[MC TCP RESYNC] invalid data_len={} from {} payload={} partial_recv={}", data_len, addr, hex_dump(payload), hex_dump(&buf));
                            }
                            let _ = buf.drain(..1).count();
                            continue;
                        }
                        let data_bytes = data_len.saturating_sub(2);
                        let frame_len = header_len.saturating_add(data_bytes);
                        if frame_len == 0 || frame_len > MAX_FRAME_LEN {
                            let dump_env = std::env::var("MELSEC_DUMP_ON_ERROR").unwrap_or_default();
                            if dump_env == "1" {
                                eprintln!("[MC TCP RESYNC] suspicious frame_len={} (max {}) from {} payload={} partial_recv={}", frame_len, MAX_FRAME_LEN, addr, hex_dump(payload), hex_dump(&buf));
                            }
                            let _ = buf.drain(..1).count();
                            continue;
                        }
                        if buf.len() < frame_len { break; }
                        let serial = u16::from_le_bytes([buf[2], buf[3]]);
                        if expected_serial == 0 || serial == expected_serial {
                            let frame = buf.drain(..frame_len).collect::<Vec<u8>>();
                            // Optionally log received payloads (hex) when requested
                            if std::env::var("LOG_MC_PAYLOADS").map(|v| v == "1").unwrap_or(false) {
                                eprintln!("[MC PAYLOAD recv] {}", hex_dump(&frame));
                            }
                            return Ok(frame);
                        } else {
                            let dump_env = std::env::var("MELSEC_DUMP_ON_ERROR").unwrap_or_default();
                            if dump_env == "1" {
                                eprintln!("[MC TCP ERROR] serial mismatch (expected=0x{:04X} got=0x{:04X}), discarding frame payload={} frame_serial=0x{:04X}", expected_serial, serial, hex_dump(payload), serial);
                            }
                            let _dropped = buf.drain(..frame_len).count();
                            continue;
                        }
                    }
                }
                Err(e) => {
                    // timeout or other read error
                    let dump_env = std::env::var("MELSEC_DUMP_ON_ERROR").unwrap_or_default();
                    if buf.is_empty() {
                        if dump_env == "1" {
                            eprintln!("[MC TCP ERROR] read timeout/error from {} payload={} err={}", addr, hex_dump(payload), e);
                        }
                        last_err = Some(e.to_string());
                        break;
                    }
                    if dump_env == "1" {
                        eprintln!("[MC TCP ERROR] timeout with partial data and no matching serial from {} payload={} partial_recv={} err={}", addr, hex_dump(payload), hex_dump(&buf), e);
                    }
                    return Err(MelsecError::Protocol(format!("no matching frame received from {} before timeout", addr)));
                }
            }
        }
    }

    Err(MelsecError::Protocol(format!("failed to send TCP to {}: {:?}", addr, last_err)))
}


// Async UDP send/recv
pub async fn send_and_recv_udp(addr: &str, payload: &[u8], timeout: Option<Duration>) -> Result<Vec<u8>, MelsecError> {
    let addrs = lookup_host(addr).await.map_err(|e| MelsecError::Protocol(format!("bad address {}: {}", addr, e)))?;
    // determine expected serial from outgoing payload (bytes 2..3 little-endian)
    let expected_serial = if payload.len() >= 4 { u16::from_le_bytes([payload[2], payload[3]]) } else { 0 };
    let max_attempts: usize = std::env::var("MELSEC_UDP_RECV_ATTEMPTS").ok().and_then(|s| s.parse().ok()).unwrap_or(3usize);

    for remote in addrs {
        let bind_addr = if remote.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
        match UdpSocket::bind(bind_addr).await {
            Ok(sock) => {
                // attempt send/receive up to max_attempts
                for attempt in 0..max_attempts {
                    if let Err(e) = sock.send_to(payload, remote).await {
                        let dump_env = std::env::var("MELSEC_DUMP_ON_ERROR").unwrap_or_default();
                        if dump_env == "1" {
                            eprintln!("[MC UDP ERROR] send_to failed addr={} payload={} attempt={} err={}", addr, hex_dump(payload), attempt+1, e);
                        }
                        continue;
                    }

                    let mut buf = vec![0u8; 65535];
                    loop {
                        let recv_res: Result<(usize, std::net::SocketAddr), std::io::Error> = if let Some(dur) = timeout {
                            match tokio_timeout(dur, sock.recv_from(&mut buf)).await {
                                Ok(Ok(r)) => Ok(r),
                                Ok(Err(e)) => Err(e),
                                Err(_) => Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "timeout")),
                            }
                        } else {
                            match sock.recv_from(&mut buf).await {
                                Ok(r) => Ok(r),
                                Err(e) => Err(e),
                            }
                        };

                        match recv_res {
                            Ok((n, _src)) => {
                                buf.truncate(n);
                                let serial = if buf.len() >= 4 { u16::from_le_bytes([buf[2], buf[3]]) } else { 0 };
                                if expected_serial == 0 || serial == expected_serial {
                                    // Optionally log received payloads (hex) when requested
                                    if std::env::var("LOG_MC_PAYLOADS").map(|v| v == "1").unwrap_or(false) {
                                        eprintln!("[MC PAYLOAD recv] {}", hex_dump(&buf));
                                    }
                                    return Ok(buf);
                                } else {
                                    let dump_env = std::env::var("MELSEC_DUMP_ON_ERROR").unwrap_or_default();
                                    if dump_env == "1" {
                                        eprintln!("[MC UDP ERROR] serial mismatch (expected=0x{:04X} got=0x{:04X}), discarding packet addr={} payload={} pkt_serial=0x{:04X}", expected_serial, serial, addr, hex_dump(payload), serial);
                                    }
                                    continue;
                                }
                            }
                            Err(e) => {
                                let dump_env = std::env::var("MELSEC_DUMP_ON_ERROR").unwrap_or_default();
                                if dump_env == "1" {
                                    eprintln!("[MC UDP ERROR] addr={} payload={} recv error on attempt {}: {}", addr, hex_dump(payload), attempt+1, e);
                                }
                                break;
                            }
                        }
                    }
                }
            }
            Err(e) => {
                let dump_env = std::env::var("MELSEC_DUMP_ON_ERROR").unwrap_or_default();
                if dump_env == "1" {
                    eprintln!("[MC UDP ERROR] bind failed {} err={}", bind_addr, e);
                }
                continue;
            }
        }
    }

    Err(MelsecError::Protocol(format!("failed to send UDP to {}", addr)))
}
