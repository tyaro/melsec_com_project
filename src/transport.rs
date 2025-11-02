use tokio::net::TcpStream;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::timeout;
use std::time::{Duration, Instant};
use crate::error::MelsecError;
use crate::parser::parse_mc3e_payload;
use crate::device::DeviceCode;
use crate::request::Mc3eRequest;
use crate::sled_cache;

/// A minimal, async transport client for Mitsubishi PLCs (MC Protocol over TCP).
pub struct MelsecClient {
    stream: TcpStream,
    timeout: Duration,
    target: Option<crate::endpoint::ConnectionTarget>,
}

impl MelsecClient {
    pub async fn connect(addr: &str) -> Result<Self, MelsecError> { Self::connect_with_timeout(addr, Duration::from_secs(10)).await }

    pub async fn connect_with_timeout(addr: &str, timeout_dur: Duration) -> Result<Self, MelsecError> {
        match timeout(timeout_dur, TcpStream::connect(addr)).await {
            Ok(Ok(stream)) => Ok(Self { stream, timeout: timeout_dur, target: None }),
            Ok(Err(e)) => Err(MelsecError::Io(e)),
            Err(_) => Err(MelsecError::Timeout),
        }
    }

    /// Connect using a ConnectionTarget (uses its `addr`).
    pub async fn connect_with_target(target: &crate::endpoint::ConnectionTarget, timeout_dur: Duration) -> Result<Self, MelsecError> {
        match timeout(timeout_dur, TcpStream::connect(&target.addr)).await {
            Ok(Ok(stream)) => Ok(Self { stream, timeout: timeout_dur, target: Some(target.clone()) }),
            Ok(Err(e)) => Err(MelsecError::Io(e)),
            Err(_) => Err(MelsecError::Timeout),
        }
    }

    /// Attach or replace the ConnectionTarget for this client.
    pub fn set_target(&mut self, target: crate::endpoint::ConnectionTarget) {
        self.target = Some(target);
    }

    /// Get a reference to the client's ConnectionTarget, if any.
    pub fn target(&self) -> Option<&crate::endpoint::ConnectionTarget> { self.target.as_ref() }

    /// Convenience: build and execute a read-words request using the client's stored ConnectionTarget.
    /// Returns an error if the client has no target set.
    pub async fn read_words_for(&mut self, device: &str, address: u32, count: u16) -> Result<Vec<u16>, MelsecError> {
        let target = self.ensure_target()?;
        let req = Mc3eRequest::for_read_words_with_target(target, device, address, count)?;
        self.read_words(req, count).await
    }

    /// Convenience: build and execute a read-bits request using the client's stored ConnectionTarget.
    /// Returns an error if the client has no target set.
    pub async fn read_bits_for(&mut self, device: &str, address: u32, count: u16) -> Result<Vec<bool>, MelsecError> {
        let target = self.ensure_target()?;
        let req = Mc3eRequest::for_read_bits_with_target(target, device, address, count)?;
        self.read_bits(req, count).await
    }

    /// Return a reference to the client's target or an explicit NoTarget error.
    fn ensure_target(&self) -> Result<&crate::endpoint::ConnectionTarget, MelsecError> {
        self.target.as_ref().ok_or(MelsecError::NoTarget)
    }

    /// Send `payload` (raw MC3E without 2-byte length), receive reply, strip optional 2-byte
    /// length prefix, parse into Mc3Response, and return the processed payload bytes (with
    /// end-code removed if present). Common logic factored out to reduce duplication.
    async fn fetch_and_extract(&mut self, payload: &[u8]) -> Result<Vec<u8>, MelsecError> {
        self.send_raw(payload).await?;
        let mut resp = self.recv_raw().await?;
        if resp.len() >= 2 {
            let len_pref = u16::from_le_bytes([resp[0], resp[1]]) as usize;
            if resp.len() == 2 + len_pref { resp = resp[2..].to_vec(); }
        }
        let frame = parse_mc3e_payload(&resp)?;
        // If parser provided explicit end_code field, honor it
        if let Some(code) = frame.end_code {
            if code != 0x0000 {
                return Err(MelsecError::Protocol(format!("PLC returned end code: 0x{:04X}", code)));
            }
            return Ok(frame.data);
        }
        // If frame indicates end code is embedded in data (has_end_code), extract and check
        if frame.has_end_code {
            if frame.data.len() < 2 { return Err(MelsecError::Protocol("response missing end code".into())); }
            let end_code = u16::from_le_bytes([frame.data[0], frame.data[1]]);
            if end_code != 0x0000 { return Err(MelsecError::Protocol(format!("PLC returned end code: 0x{:04X}", end_code))); }
            return Ok(frame.data[2..].to_vec());
        }
        // Otherwise return raw data
        Ok(frame.data)
    }

    pub async fn send_raw(&mut self, data: &[u8]) -> Result<(), MelsecError> {
        match timeout(self.timeout, AsyncWriteExt::write_all(&mut self.stream, data)).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) => Err(MelsecError::Io(e)),
            Err(_) => Err(MelsecError::Timeout),
        }
    }

    pub async fn recv_raw(&mut self) -> Result<Vec<u8>, MelsecError> {
        let mut buf = vec![0u8; 8192];
        let n = match timeout(self.timeout, AsyncReadExt::read(&mut self.stream, &mut buf)).await {
            Ok(Ok(n)) => n,
            Ok(Err(e)) => return Err(MelsecError::Io(e)),
            Err(_) => return Err(MelsecError::Timeout),
        };
        buf.truncate(n);
        Ok(buf)
    }

    pub async fn recv_frame(&mut self) -> Result<Vec<u8>, MelsecError> { Ok(self.recv_raw().await?) }

    // (removed unused helpers `read_available` and `read_exact_timeout` during refactor)

    pub async fn exchange_raw(&mut self, request: &[u8]) -> Result<Vec<u8>, MelsecError> {
        self.send_raw(request).await?;
        let res = self.recv_raw().await?;
        Ok(res)
    }

    pub fn build_mc_frame(payload: &[u8]) -> Vec<u8> {
        let len = payload.len() as u16;
        let mut v = Vec::with_capacity(2 + payload.len());
        v.extend_from_slice(&len.to_le_bytes());
        v.extend_from_slice(payload);
        v
    }

    pub fn device_name_to_code(name: &str) -> Result<u8, MelsecError> { DeviceCode::from_name(name) }

    /// Build a read-words request and return the raw payload (without 2-byte length prefix).
    ///
    /// NOTE: this is a breaking API change — callers should construct a `Mc3eRequest` instead
    /// of passing device/address/count.
    pub fn build_read_words_request(device: &str, address: u32, count: u16) -> Result<Mc3eRequest, MelsecError> {
        let req = Mc3eRequest::for_read_words(device, address, count)?;
        Ok(req)
    }

    /// Execute a read-words request built as a `Mc3eRequest` and return word values.
    pub async fn read_words(&mut self, req: Mc3eRequest, count: u16) -> Result<Vec<u16>, MelsecError> {
        let payload = req.build_payload();
        let payload_hex = payload.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
        println!("[MC SEND RAW] payload (no length): {}", payload_hex);
        let data = self.fetch_and_extract(&payload).await?;
        let expected_len = (count as usize) * 2;
        if data.len() < expected_len { return Err(MelsecError::Protocol(format!("response too short: {} < {}", data.len(), expected_len))); }
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count as usize {
            let lo = data[i*2] as u16;
            let hi = data[i*2 + 1] as u16;
            out.push((hi << 8) | lo);
        }
        Ok(out)
    }

    /// Build a read-bits request and return `Mc3eRequest`.
    pub fn build_read_bits_request(device: &str, address: u32, count: u16) -> Result<Mc3eRequest, MelsecError> {
        let req = Mc3eRequest::for_read_bits(device, address, count)?;
        Ok(req)
    }

    /// Execute a read-bits request provided as a `Mc3eRequest` and return bit values.
    pub async fn read_bits(&mut self, req: Mc3eRequest, count: u16) -> Result<Vec<bool>, MelsecError> {
        let payload = req.build_payload();
        let payload_hex = payload.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
        println!("[MC SEND RAW] payload (no length): {}", payload_hex);
        let data = self.fetch_and_extract(&payload).await?;
        if data.len() < count as usize { return Err(MelsecError::Protocol(format!("bit response too short: {} < {}", data.len(), count))); }
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count as usize { out.push(data[i] != 0x00); }
        Ok(out)
    }

    /// Execute a write-words request provided as a `Mc3eRequest`.
    /// On success returns Ok(()). The fetch_and_extract helper will validate PLC end-codes.
    pub async fn write_words(&mut self, req: Mc3eRequest) -> Result<(), MelsecError> {
        let payload = req.build_payload();
        let payload_hex = payload.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
        println!("[MC SEND RAW] payload (no length): {}", payload_hex);
        let _ = self.fetch_and_extract(&payload).await?; // will error on non-zero end code
        Ok(())
    }

    /// Convenience: build and execute a write-words request using the client's stored ConnectionTarget.
    /// `values` are words to write (each u16). Returns an error if the client has no target set.
    pub async fn write_words_for(&mut self, device: &str, address: u32, values: &[u16]) -> Result<(), MelsecError> {
        let target = self.ensure_target()?;
        // build request_data: command(2 BE) + subcommand(2 BE) + start_addr(3 LE) + device_code(1) + count(2 LE) + data(words LE)
        use crate::mc3e::{MC3E_CMD_WRITE_WORD, MC3E_SUBCMD_Q_WORD};
        let mut req_data: Vec<u8> = Vec::new();
        req_data.extend_from_slice(&MC3E_CMD_WRITE_WORD.to_be_bytes());
        req_data.extend_from_slice(&MC3E_SUBCMD_Q_WORD.to_be_bytes());
        req_data.push((address & 0xFF) as u8);
        req_data.push(((address >> 8) & 0xFF) as u8);
        req_data.push(((address >> 16) & 0xFF) as u8);
        let dev_code = DeviceCode::from_name(device)?;
        req_data.push(dev_code);
        let count = values.len() as u16;
        req_data.extend_from_slice(&count.to_le_bytes());
        for v in values { req_data.extend_from_slice(&v.to_le_bytes()); }

        let req = Mc3eRequest::new(req_data, target.access_route, target.monitor_timer);
        // send raw then recv to capture the raw response for debugging/inspection
        let payload = req.build_payload();
        let payload_hex = payload.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
        println!("[MC SEND RAW] payload (no length): {}", payload_hex);
        // send
        self.send_raw(&payload).await?;
        // receive raw reply and print it (this is the raw MC3E frame possibly with 2-byte len)
        let mut resp = self.recv_raw().await?;
        let raw_hex = resp.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
        println!("[MC RECV RAW after write_words_for] {}", raw_hex);

        // now process the response similarly to fetch_and_extract
        if resp.len() >= 2 {
            let len_pref = u16::from_le_bytes([resp[0], resp[1]]) as usize;
            if resp.len() == 2 + len_pref { resp = resp[2..].to_vec(); }
        }
        let frame = parse_mc3e_payload(&resp)?;
        // Treat only 0x0000 as success here; parser fixes ensure end_code is read correctly.
        if let Some(code) = frame.end_code {
            if code != 0x0000 { return Err(MelsecError::Protocol(format!("PLC returned end code: 0x{:04X}", code))); }
            return Ok(());
        }
        if frame.has_end_code {
            if frame.data.len() < 2 { return Err(MelsecError::Protocol("response missing end code".into())); }
            let end_code = u16::from_le_bytes([frame.data[0], frame.data[1]]);
            if end_code != 0x0000 { return Err(MelsecError::Protocol(format!("PLC returned end code: 0x{:04X}", end_code))); }
            return Ok(());
        }
        Ok(())
    }

    pub async fn connect_with_sled(addr: &str, db_path: &str, timeout_dur: Duration) -> Result<Self, MelsecError> {
        sled_cache::open_sled_db(db_path)?;
        Self::connect_with_timeout(addr, timeout_dur).await
    }

    pub fn sled_put(key: &str, value: &str) -> Result<(), MelsecError> { sled_cache::sled_put(key, value) }
    pub fn sled_remove(key: &str) -> Result<(), MelsecError> { sled_cache::sled_remove(key) }
    pub fn sled_list() -> Result<Vec<(String,String)>, MelsecError> { sled_cache::sled_list() }

    /// Start a tokio-based sled watcher that refreshes the in-memory cache every
    /// `interval_secs` seconds. Returns a `SledWatcher` which can be stopped.
    pub async fn start_sled_watcher(&self, interval_secs: u64) -> Result<crate::sled_cache::SledWatcher, MelsecError> {
        crate::sled_cache::start_sled_watcher_async(interval_secs).await
    }

    pub async fn exchange_frame(&mut self, request: &[u8]) -> Result<Vec<u8>, MelsecError> {
        self.send_raw(request).await?;
        let response = self.recv_frame().await?;
        Ok(response)
    }
}

pub struct StreamParser {
    stream: TcpStream,
    timeout: Duration,
    acc: Vec<u8>,
}

impl StreamParser {
    pub async fn next_frame(&mut self) -> Result<Vec<u8>, MelsecError> {
        const MAX_REASONABLE_FRAME: usize = 16 * 1024;
        let per_read = Duration::from_millis(500);
        let start = Instant::now();
        loop {
            if self.acc.len() >= 2 {
                let len_le = u16::from_le_bytes([self.acc[0], self.acc[1]]) as usize;
                if len_le > 0 && len_le <= MAX_REASONABLE_FRAME {
                    if self.acc.len() >= 2 + len_le {
                        let payload = self.acc[2..2 + len_le].to_vec();
                        self.acc.drain(0..2 + len_le);
                        return Ok(payload);
                    }
                }
            }
            if self.acc.len() >= 3 {
                for j in 0..(self.acc.len() - 1) {
                    if (self.acc[j] == 0x50 || self.acc[j] == 0xD0) && self.acc.get(j + 1) == Some(&0x00u8) {
                        if j >= 2 {
                            let start_idx = j - 2;
                            let len_le = u16::from_le_bytes([self.acc[start_idx], self.acc[start_idx + 1]]) as usize;
                            if len_le > 0 && len_le <= MAX_REASONABLE_FRAME {
                                if self.acc.len() >= start_idx + 2 + len_le {
                                    let payload = self.acc[start_idx + 2..start_idx + 2 + len_le].to_vec();
                                    self.acc.drain(0..start_idx + 2 + len_le);
                                    return Ok(payload);
                                }
                                break;
                            }
                        }
                    }
                }
            }
            if self.acc.len() >= 2 && (self.acc[0] & 0x80) != 0 && (self.acc[1] == 0x50 || self.acc[1] == 0xD0) {
                let len_low = self.acc[0] & 0x7F;
                let assumed_len = len_low as usize;
                if self.acc.len() >= 1 + assumed_len {
                    let payload = self.acc[1..1 + assumed_len].to_vec();
                    self.acc.drain(0..1 + assumed_len);
                    return Ok(payload);
                }
                let extra_deadline = Instant::now() + Duration::from_secs(3);
                let mut remaining = assumed_len.saturating_sub(self.acc.len().saturating_sub(1));
                while remaining > 0 && Instant::now().duration_since(start) < self.timeout && Instant::now() < extra_deadline {
                    let mut tmp = vec![0u8; remaining.min(4096)];
                    match timeout(Duration::from_millis(700), AsyncReadExt::read(&mut self.stream, &mut tmp)).await {
                        Ok(Ok(0)) => break,
                        Ok(Ok(n)) => { tmp.truncate(n); self.acc.extend_from_slice(&tmp); remaining = remaining.saturating_sub(n); continue; }
                        Ok(Err(e)) => return Err(MelsecError::Io(e)),
                        Err(_) => continue,
                    }
                }
                if self.acc.len() >= 1 + assumed_len {
                    let payload = self.acc[1..1 + assumed_len].to_vec();
                    self.acc.drain(0..1 + assumed_len);
                    return Ok(payload);
                }
            }
            if start.elapsed() >= self.timeout { break; }
            let mut tmp = vec![0u8; 4096];
            match timeout(per_read, AsyncReadExt::read(&mut self.stream, &mut tmp)).await {
                Ok(Ok(0)) => break,
                Ok(Ok(n)) => { tmp.truncate(n); let hex = tmp.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" "); println!("[STREAM PARSER DEBUG] read {} bytes: {}", n, hex); self.acc.extend_from_slice(&tmp); continue; }
                Ok(Err(e)) => return Err(MelsecError::Io(e)),
                Err(_) => continue,
            }
        }
        Err(MelsecError::Protocol(format!("stream parser timeout or incomplete frame (acc_len={})", self.acc.len())))
    }
}

impl MelsecClient {
    pub fn into_stream_parser(self) -> StreamParser { StreamParser { stream: self.stream, timeout: self.timeout, acc: Vec::new() } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn test_recv_frame() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let resp = vec![0xDE, 0xAD, 0xBE, 0xEF];
            socket.write_all(&resp).await.unwrap();
        });

        let mut client = MelsecClient::connect(&format!("{}", addr)).await.unwrap();
        let frame = client.recv_frame().await.unwrap();
        assert_eq!(frame, vec![0xDE, 0xAD, 0xBE, 0xEF]);

        server.await.unwrap();
    }

    #[tokio::test]
    async fn test_exchange_frame() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let _ = socket.read(&mut buf).await;
            let resp = vec![0xDE, 0xAD, 0xBE, 0xEF];
            socket.write_all(&resp).await.unwrap();
        });

        let mut client = MelsecClient::connect(&format!("{}", addr)).await.unwrap();
        let request = vec![0x01, 0x02, 0x03, 0x04];
        let response = client.exchange_frame(&request).await.unwrap();
        assert_eq!(response, vec![0xDE, 0xAD, 0xBE, 0xEF]);

        server.await.unwrap();
    }

    #[tokio::test]
    async fn test_build_and_read_words_flow() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 1024];
            let n = socket.read(&mut buf).await.unwrap();
            buf.truncate(n);
            assert!(buf.len() >= 13);
            assert_eq!(buf[0], 0x50);
            assert_eq!(buf[1], 0x00);
            // Command is encoded big-endian (0x0104 -> bytes 0x01, 0x04)
            assert_eq!(buf[11], 0x01);
            assert_eq!(buf[12], 0x04);
            let resp_payload = vec![0x50, 0x00, 0x22, 0x11, 0x44, 0x33];
            socket.write_all(&resp_payload).await.unwrap();
        });

    let mut client = MelsecClient::connect(&format!("{}", addr)).await.unwrap();
    let target = crate::endpoint::ConnectionTarget::direct(format!("{}", addr));
    let req = Mc3eRequest::for_read_words_with_target(&target, "D", 0, 2).unwrap();
    let words = client.read_words(req, 2).await.unwrap();
        assert_eq!(words, vec![0x1122u16, 0x3344u16]);

        server.await.unwrap();
    }

    #[tokio::test]
    async fn test_read_bits_flow() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 1024];
            let n = socket.read(&mut buf).await.unwrap();
            buf.truncate(n);
            assert!(buf.len() >= 13);
            assert_eq!(buf[0], 0x50);
            assert_eq!(buf[1], 0x00);
            // Command is encoded big-endian (0x0104 -> bytes 0x01, 0x04)
            assert_eq!(buf[11], 0x01);
            assert_eq!(buf[12], 0x04);
            let resp_payload = vec![0x50, 0x00, 0x01, 0x00, 0x01];
            socket.write_all(&resp_payload).await.unwrap();
        });

    let mut client = MelsecClient::connect(&format!("{}", addr)).await.unwrap();
    let target = crate::endpoint::ConnectionTarget::local(format!("{}", addr));
    let req = Mc3eRequest::for_read_bits_with_target(&target, "M", 10, 3).unwrap();
    let bits = client.read_bits(req, 3).await.unwrap();
        assert_eq!(bits, vec![true, false, true]);

        server.await.unwrap();
    }

    #[tokio::test]
    async fn test_write_words_flow() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 1024];
            let n = socket.read(&mut buf).await.unwrap();
            buf.truncate(n);
            assert!(buf.len() >= 13);
            assert_eq!(buf[0], 0x50);
            assert_eq!(buf[1], 0x00);
            // Write command encoded big-endian (0x0114 -> bytes 0x01, 0x14)
            assert_eq!(buf[11], 0x01);
            assert_eq!(buf[12], 0x14);
            // Respond with a minimal MC3E response containing only end code (0x0000).
            // Pad to 13 bytes so `parse_mc3e_payload` will treat the frame as having a subheader
            // (the parser checks for >=13 bytes to select the subheader+access_route branch).
            let resp_payload = vec![0x50, 0x00, 0x00, 0xFF, 0xFF, 0x03, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00];
            socket.write_all(&resp_payload).await.unwrap();
        });

        let mut client = MelsecClient::connect(&format!("{}", addr)).await.unwrap();
        let target = crate::endpoint::ConnectionTarget::direct(format!("{}", addr));
        client.set_target(target);
        // Write two words to address 1000
        let values = vec![0x1122u16, 0x3344u16];
        client.write_words_for("D", 1000u32, &values).await.unwrap();

        server.await.unwrap();
    }
}
