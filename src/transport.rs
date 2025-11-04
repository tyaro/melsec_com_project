use crate::device::DeviceCode;
use crate::error::MelsecError;
use crate::parser::parse_mc_payload;
use crate::request::McRequest;
use crate::response::McResponse;
use crate::sled_cache;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::OwnedWriteHalf;
use tokio::net::TcpStream;
use tokio::sync::{oneshot, Mutex as AsyncMutex};
use tokio::task::JoinHandle;
use tokio::time::timeout;

/// A minimal, async transport client for Mitsubishi PLCs (MC Protocol over TCP).
///
/// We create a few local type aliases to reduce `type_complexity` in the public struct
/// and make the declaration easier to read while keeping the runtime behaviour unchanged.
type OutstandingMap = Arc<AsyncMutex<HashMap<u16, oneshot::Sender<Result<McResponse, MelsecError>>>>>;
type PendingPlain = Arc<AsyncMutex<Option<oneshot::Sender<Result<McResponse, MelsecError>>>>>;
type PendingRaw = Arc<AsyncMutex<Option<oneshot::Sender<Vec<u8>>>>>;

pub struct MelsecClient {
    write_half: OwnedWriteHalf,
    timeout: Duration,
    target: Option<crate::endpoint::ConnectionTarget>,
    // Monotonic serial counter for MC4E requests. 0 is reserved/unused.
    serial_counter: u16,
    // Outstanding map for MC4E responses: serial -> oneshot sender for parsed McResponse
    outstanding: OutstandingMap,
    // Pending slot for MC3E-style responses without serial (only one allowed at a time)
    pending_plain: PendingPlain,
    // Pending raw receive slot for callers that want the raw frame bytes (recv_raw/exchange_frame)
    pending_raw: PendingRaw,
    // Background read task handle so it stays alive
    _read_task: JoinHandle<()>,
}

// Previously an async-trait impl of a `TransportClient` lived here. We now use the
// enum-based adapter in `transport_adapter.rs` to avoid dynamic dispatch.

impl MelsecClient {
    pub async fn connect(addr: &str) -> Result<Self, MelsecError> {
        Self::connect_with_timeout(addr, Duration::from_secs(10)).await
    }

    pub async fn connect_with_timeout(
        addr: &str,
        timeout_dur: Duration,
    ) -> Result<Self, MelsecError> {
        match timeout(timeout_dur, TcpStream::connect(addr)).await {
            Ok(Ok(stream)) => {
                let (read_half, write_half) = stream.into_split();
                let outstanding = Arc::new(AsyncMutex::new(HashMap::<
                    u16,
                    oneshot::Sender<Result<McResponse, MelsecError>>,
                >::new()));
                let pending_plain = Arc::new(AsyncMutex::new(
                    None::<oneshot::Sender<Result<McResponse, MelsecError>>>,
                ));
                let pending_raw = Arc::new(AsyncMutex::new(None::<oneshot::Sender<Vec<u8>>>));
                let ot_clone = outstanding.clone();
                let pp_clone = pending_plain.clone();
                let pr_clone = pending_raw.clone();
                let read_task = tokio::spawn(async move {
                    // background read loop using accumulator + try_extract_payload
                    let mut rh = read_half;
                    let mut acc: Vec<u8> = Vec::new();
                    loop {
                        let mut tmp = vec![0u8; 8192];
                        match rh.read(&mut tmp).await {
                            Ok(0) => break, // EOF
                            Ok(n) => {
                                tmp.truncate(n);
                                acc.extend_from_slice(&tmp);
                                // extract zero or more complete payloads from acc
                                while let Some(payload) = try_extract_payload(&mut acc) {
                                    if let Ok(frame) = parse_mc_payload(&payload) {
                                        if let Some(serial) = frame.serial_number {
                                            let mut m = ot_clone.lock().await;
                                            if let Some(tx) = m.remove(&serial) {
                                                let _ = tx.send(Ok(frame));
                                            }
                                        } else {
                                            let mut pp = pp_clone.lock().await;
                                            if let Some(tx) = pp.take() {
                                                let _ = tx.send(Ok(frame));
                                            }
                                        }
                                    }
                                }
                                // deliver raw bytes of this read to pending_raw if awaited
                                let raw = tmp.clone();
                                let mut pr = pr_clone.lock().await;
                                if let Some(tx) = pr.take() {
                                    let _ = tx.send(raw);
                                }
                                continue;
                            }
                            Err(_) => break,
                        }
                    }
                });
                Ok(Self {
                    write_half,
                    timeout: timeout_dur,
                    target: None,
                    serial_counter: 1,
                    outstanding,
                    pending_plain,
                    pending_raw,
                    _read_task: read_task,
                })
            }
            Ok(Err(e)) => Err(MelsecError::Io(e)),
            Err(_) => Err(MelsecError::Timeout),
        }
    }

    /// Connect using a ConnectionTarget (uses its `addr`).
    pub async fn connect_with_target(
        target: &crate::endpoint::ConnectionTarget,
        timeout_dur: Duration,
    ) -> Result<Self, MelsecError> {
        match timeout(timeout_dur, TcpStream::connect(&target.addr)).await {
            Ok(Ok(stream)) => {
                let (read_half, write_half) = stream.into_split();
                let outstanding = Arc::new(AsyncMutex::new(HashMap::<
                    u16,
                    oneshot::Sender<Result<McResponse, MelsecError>>,
                >::new()));
                let pending_plain = Arc::new(AsyncMutex::new(
                    None::<oneshot::Sender<Result<McResponse, MelsecError>>>,
                ));
                let pending_raw = Arc::new(AsyncMutex::new(None::<oneshot::Sender<Vec<u8>>>));
                let ot_clone = outstanding.clone();
                let pp_clone = pending_plain.clone();
                let pr_clone = pending_raw.clone();
                let read_task = tokio::spawn(async move {
                    let mut rh = read_half;
                    let mut acc: Vec<u8> = Vec::new();
                    loop {
                        let mut tmp = vec![0u8; 8192];
                        match rh.read(&mut tmp).await {
                            Ok(0) => break,
                            Ok(n) => {
                                tmp.truncate(n);
                                acc.extend_from_slice(&tmp);
                                while let Some(payload) = try_extract_payload(&mut acc) {
                                    if let Ok(frame) = parse_mc_payload(&payload) {
                                        if let Some(serial) = frame.serial_number {
                                            let mut m = ot_clone.lock().await;
                                            if let Some(tx) = m.remove(&serial) {
                                                let _ = tx.send(Ok(frame));
                                            }
                                        } else {
                                            let mut pp = pp_clone.lock().await;
                                            if let Some(tx) = pp.take() {
                                                let _ = tx.send(Ok(frame));
                                            }
                                        }
                                    }
                                }
                                let raw = tmp.clone();
                                let mut pr = pr_clone.lock().await;
                                if let Some(tx) = pr.take() {
                                    let _ = tx.send(raw);
                                }
                                continue;
                            }
                            Err(_) => break,
                        }
                    }
                });
                Ok(Self {
                    write_half,
                    timeout: timeout_dur,
                    target: Some(target.clone()),
                    serial_counter: 1,
                    outstanding,
                    pending_plain,
                    pending_raw,
                    _read_task: read_task,
                })
            }
            Ok(Err(e)) => Err(MelsecError::Io(e)),
            Err(_) => Err(MelsecError::Timeout),
        }
    }

    /// Attach or replace the ConnectionTarget for this client.
    pub fn set_target(&mut self, target: crate::endpoint::ConnectionTarget) {
        self.target = Some(target);
    }

    /// Get a reference to the client's ConnectionTarget, if any.
    pub fn target(&self) -> Option<&crate::endpoint::ConnectionTarget> {
        self.target.as_ref()
    }

    /// Convenience: build and execute a read-words request using the client's stored ConnectionTarget.
    /// Returns an error if the client has no target set.
    pub async fn read_words_for(
        &mut self,
        device: &str,
        address: u32,
        count: u16,
    ) -> Result<Vec<u16>, MelsecError> {
        let target = self.ensure_target()?;
    let req = McRequest::for_read_words_with_target(target, device, address, count)?;
    self.read_words(req, count).await
    }

    /// Convenience: build and execute a read-bits request using the client's stored ConnectionTarget.
    /// Returns an error if the client has no target set.
    pub async fn read_bits_for(
        &mut self,
        device: &str,
        address: u32,
        count: u16,
    ) -> Result<Vec<bool>, MelsecError> {
        let target = self.ensure_target()?;
    let req = McRequest::for_read_bits_with_target(target, device, address, count)?;
    self.read_bits(req, count).await
    }

    /// Return a reference to the client's target or an explicit NoTarget error.
    fn ensure_target(&self) -> Result<&crate::endpoint::ConnectionTarget, MelsecError> {
        self.target.as_ref().ok_or(MelsecError::NoTarget)
    }

    /// Allocate the next serial number for MC4E requests.
    fn alloc_serial(&mut self) -> u16 {
        let s = self.serial_counter;
        // advance, skipping 0
        self.serial_counter = self.serial_counter.wrapping_add(1);
        if self.serial_counter == 0 {
            self.serial_counter = 1;
        }
        s
    }

    /// Internal helper: send payload and wait for parsed McResponse via background reader.
    async fn send_and_wait(
        &mut self,
        payload: &[u8],
        expected_serial: Option<u16>,
    ) -> Result<McResponse, MelsecError> {
        // We'll possibly need to rewrite the payload if it's an MC4E frame with a zero serial.
        let mut to_send = payload.to_vec();
        let mut expected = expected_serial;
        // detect MC4E subheader at start
        if to_send.len() >= 4
            && to_send[0] == crate::mc4e::MC4E_SUBHEADER_REQUEST[0]
            && to_send[1] == crate::mc4e::MC4E_SUBHEADER_REQUEST[1]
        {
            let cur_serial = u16::from_le_bytes([to_send[2], to_send[3]]);
            if cur_serial == 0 {
                // allocate and write serial
                let s = self.alloc_serial();
                to_send[2] = (s & 0xFF) as u8;
                to_send[3] = ((s >> 8) & 0xFF) as u8;
                expected = Some(s);
            } else {
                expected = Some(cur_serial);
            }
        }

        // Prepare oneshot
        let (tx, rx) = oneshot::channel();
        if let Some(serial) = expected {
            // insert into outstanding map
            let mut m = self.outstanding.lock().await;
            m.insert(serial, tx);
        } else {
            // plain MC3E without serial: ensure no other plain pending
            let mut pp = self.pending_plain.lock().await;
            if pp.is_some() {
                return Err(MelsecError::Protocol(
                    "another non-serial request is pending".into(),
                ));
            }
            *pp = Some(tx);
        }

        // send
        match timeout(
            self.timeout,
            AsyncWriteExt::write_all(&mut self.write_half, &to_send),
        )
        .await
        {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(MelsecError::Io(e)),
            Err(_) => return Err(MelsecError::Timeout),
        }

        // wait for response with timeout
        match timeout(self.timeout, rx).await {
            Ok(Ok(Ok(frame))) => Ok(frame),
            Ok(Ok(Err(e))) => Err(e),
            Ok(Err(_canceled)) => Err(MelsecError::Protocol("response sender dropped".into())),
            Err(_) => {
                // timeout: cleanup outstanding entry if present
                if let Some(serial) = expected {
                    let mut m = self.outstanding.lock().await;
                    m.remove(&serial);
                } else {
                    let mut pp = self.pending_plain.lock().await;
                    pp.take();
                }
                Err(MelsecError::Timeout)
            }
        }
    }

    /// Send `payload` (raw MC3E/MC4E), parse into McResponse, and return the processed
    /// payload bytes (with end-code removed if present). Common logic factored out to
    /// reduce duplication.
    async fn fetch_and_extract(
        &mut self,
        payload: &[u8],
        expected_serial: Option<u16>,
    ) -> Result<Vec<u8>, MelsecError> {
        let frame = self.send_and_wait(payload, expected_serial).await?;
        // If parser provided explicit end_code field, honor it
        if let Some(code) = frame.end_code {
            if code != 0x0000 {
                return Err(MelsecError::Protocol(format!(
                    "PLC returned end code: 0x{:04X}",
                    code
                )));
            }
            return Ok(frame.data);
        }
        // If frame indicates end code is embedded in data (has_end_code), extract and check
        if frame.has_end_code {
            if frame.data.len() < 2 {
                return Err(MelsecError::Protocol("response missing end code".into()));
            }
            let end_code = u16::from_le_bytes([frame.data[0], frame.data[1]]);
            if end_code != 0x0000 {
                return Err(MelsecError::Protocol(format!(
                    "PLC returned end code: 0x{:04X}",
                    end_code
                )));
            }
            return Ok(frame.data[2..].to_vec());
        }
        // Otherwise return raw data
        Ok(frame.data)
    }

    pub async fn send_raw(&mut self, data: &[u8]) -> Result<(), MelsecError> {
        match timeout(
            self.timeout,
            AsyncWriteExt::write_all(&mut self.write_half, data),
        )
        .await
        {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) => Err(MelsecError::Io(e)),
            Err(_) => Err(MelsecError::Timeout),
        }
    }

    pub async fn recv_raw(&mut self) -> Result<Vec<u8>, MelsecError> {
        // Wait for raw bytes delivered by the background reader
        let (tx, rx) = oneshot::channel();
        {
            let mut pr = self.pending_raw.lock().await;
            if pr.is_some() {
                return Err(MelsecError::Protocol("another recv_raw is pending".into()));
            }
            *pr = Some(tx);
        }
        match timeout(self.timeout, rx).await {
            Ok(Ok(buf)) => Ok(buf),
            Ok(Err(_)) => Err(MelsecError::Protocol("recv_raw sender dropped".into())),
            Err(_) => {
                let mut pr = self.pending_raw.lock().await;
                pr.take();
                Err(MelsecError::Timeout)
            }
        }
    }

    pub async fn recv_frame(&mut self) -> Result<Vec<u8>, MelsecError> {
        self.recv_raw().await
    }

    // (removed unused helpers `read_available` and `read_exact_timeout` during refactor)

    pub async fn exchange_raw(&mut self, request: &[u8]) -> Result<Vec<u8>, MelsecError> {
        self.send_raw(request).await?;
        let res = self.recv_raw().await?;
        Ok(res)
    }

    // build_mc_frame removed: library sends raw payloads.

    pub fn device_name_to_code(name: &str) -> Result<u8, MelsecError> {
        DeviceCode::from_name(name)
    }

    /// Build a read-words request and return the raw payload.
    ///
    /// NOTE: this is a breaking API change — callers should construct a `McRequest` instead
    /// of passing device/address/count.
    pub fn build_read_words_request(
        device: &str,
        address: u32,
        count: u16,
    ) -> Result<McRequest, MelsecError> {
        let req = McRequest::for_read_words(device, address, count)?;
        Ok(req)
    }

    /// Execute a read-words request built as a `McRequest` and return word values.
    pub async fn read_words(
        &mut self,
        req: McRequest,
        count: u16,
    ) -> Result<Vec<u16>, MelsecError> {
        // Possibly allocate a serial for MC4E requests
        let mut req = req;
        if req.serial_number.is_none() && req.subheader == crate::mc4e::MC4E_SUBHEADER_REQUEST {
            req.serial_number = Some(self.alloc_serial());
        }
        let payload = req.build_payload();
        let payload_hex = payload
            .iter()
            .map(|b| format!("{:02X}", b))
            .collect::<Vec<_>>()
            .join(" ");
        println!("[MC SEND RAW] payload: {}", payload_hex);
        let data = self.fetch_and_extract(&payload, req.serial_number).await?;
        let expected_len = (count as usize) * 2;
        if data.len() < expected_len {
            return Err(MelsecError::Protocol(format!(
                "response too short: {} < {}",
                data.len(),
                expected_len
            )));
        }
        let mut out = Vec::with_capacity(count as usize);
        for chunk in data.chunks(2).take(count as usize) {
            let lo = chunk[0] as u16;
            let hi = chunk[1] as u16;
            out.push((hi << 8) | lo);
        }
        Ok(out)
    }

    /// Build a read-bits request and return `McRequest`.
    pub fn build_read_bits_request(
        device: &str,
        address: u32,
        count: u16,
    ) -> Result<McRequest, MelsecError> {
        let req = McRequest::for_read_bits(device, address, count)?;
        Ok(req)
    }

    /// Execute a read-bits request provided as a `McRequest` and return bit values.
    pub async fn read_bits(
        &mut self,
        req: McRequest,
        count: u16,
    ) -> Result<Vec<bool>, MelsecError> {
        let mut req = req;
        if req.serial_number.is_none() && req.subheader == crate::mc4e::MC4E_SUBHEADER_REQUEST {
            req.serial_number = Some(self.alloc_serial());
        }
        let payload = req.build_payload();
        let payload_hex = payload
            .iter()
            .map(|b| format!("{:02X}", b))
            .collect::<Vec<_>>()
            .join(" ");
        println!("[MC SEND RAW] payload: {}", payload_hex);
        let data = self.fetch_and_extract(&payload, req.serial_number).await?;
        let mut out = Vec::with_capacity(count as usize);
        // First try: device returns 1 byte per point (each byte is 0x00 or non-zero)
        if data.len() >= count as usize {
            out.extend(data.iter().take(count as usize).map(|b| *b != 0x00));
            return Ok(out);
        }
        // Second try: device packs 2 points per byte. We expect data.len()*2 >= count
        if data.len() * 2 >= count as usize {
            out.extend((0..count as usize).map(|i| {
                let byte_index = i / 2;
                let is_first = (i % 2) == 0; // even index -> point0 in the byte
                let b = data[byte_index];
                // Mapping per device: bit4 -> point0, bit0 -> point1
                if is_first {
                    (b & 0x10) != 0
                } else {
                    (b & 0x01) != 0
                }
            }));
            return Ok(out);
        }
        Err(MelsecError::Protocol(format!(
            "bit response too short: {} < {}",
            data.len(),
            count
        )))
    }

    /// Execute a write-words request provided as a `McRequest`.
    /// On success returns Ok(()). The fetch_and_extract helper will validate PLC end-codes.
    pub async fn write_words(&mut self, req: McRequest) -> Result<(), MelsecError> {
        let mut req = req;
        if req.serial_number.is_none() && req.subheader == crate::mc4e::MC4E_SUBHEADER_REQUEST {
            req.serial_number = Some(self.alloc_serial());
        }
        let payload = req.build_payload();
        let payload_hex = payload
            .iter()
            .map(|b| format!("{:02X}", b))
            .collect::<Vec<_>>()
            .join(" ");
        println!("[MC SEND RAW] payload: {}", payload_hex);
        let _ = self.fetch_and_extract(&payload, req.serial_number).await?; // will error on non-zero end code
        Ok(())
    }

    /// Convenience: build and execute a write-words request using the client's stored ConnectionTarget.
    /// `values` are words to write (each u16). Returns an error if the client has no target set.
    pub async fn write_words_for(
        &mut self,
        device: &str,
        address: u32,
        values: &[u16],
    ) -> Result<(), MelsecError> {
        let target = self.ensure_target()?;
        // build request_data: command(2 BE) + subcommand(2 BE) + start_addr(3 LE) + device_code(1) + count(2 LE) + data(words LE)
        use crate::mc4e::{MC_CMD_WRITE_WORD, MC_SUBCMD_Q_WORD};
        let mut req_data: Vec<u8> = Vec::new();
        req_data.extend_from_slice(&MC_CMD_WRITE_WORD.to_be_bytes());
        req_data.extend_from_slice(&MC_SUBCMD_Q_WORD.to_be_bytes());
        req_data.push((address & 0xFF) as u8);
        req_data.push(((address >> 8) & 0xFF) as u8);
        req_data.push(((address >> 16) & 0xFF) as u8);
        let dev_code = DeviceCode::from_name(device)?;
        req_data.push(dev_code);
        let count = values.len() as u16;
        req_data.extend_from_slice(&count.to_le_bytes());
        for v in values {
            req_data.extend_from_slice(&v.to_le_bytes());
        }

    let req = McRequest::new(req_data, target.access_route, target.monitor_timer);
        // send raw then recv to capture the raw response for debugging/inspection
        let mut req = req;
        if req.serial_number.is_none() && req.subheader == crate::mc4e::MC4E_SUBHEADER_REQUEST {
            req.serial_number = Some(self.alloc_serial());
        }
        let payload = req.build_payload();
        let payload_hex = payload
            .iter()
            .map(|b| format!("{:02X}", b))
            .collect::<Vec<_>>()
            .join(" ");
        println!("[MC SEND RAW] payload: {}", payload_hex);
        // send
        self.send_raw(&payload).await?;
        // receive raw reply and print it (this is the raw MC3E frame)
        let resp = self.recv_raw().await?;
        let raw_hex = resp
            .iter()
            .map(|b| format!("{:02X}", b))
            .collect::<Vec<_>>()
            .join(" ");
        println!("[MC RECV RAW after write_words_for] {}", raw_hex);

        // now process the response similarly to fetch_and_extract (no 2-byte length prefix handling)
                let frame = parse_mc_payload(&resp)?;
        // If we expected an MC4E serial, validate it here as well
        if let Some(expected) = req.serial_number {
            if let Some(got) = frame.serial_number {
                if got != expected {
                    return Err(MelsecError::Protocol(format!(
                        "serial mismatch: expected {}, got {}",
                        expected, got
                    )));
                }
            } else {
                return Err(MelsecError::Protocol("response missing MC4E serial".into()));
            }
        }
        // Treat only 0x0000 as success here; parser fixes ensure end_code is read correctly.
        if let Some(code) = frame.end_code {
            if code != 0x0000 {
                return Err(MelsecError::Protocol(format!(
                    "PLC returned end code: 0x{:04X}",
                    code
                )));
            }
            return Ok(());
        }
        if frame.has_end_code {
            if frame.data.len() < 2 {
                return Err(MelsecError::Protocol("response missing end code".into()));
            }
            let end_code = u16::from_le_bytes([frame.data[0], frame.data[1]]);
            if end_code != 0x0000 {
                return Err(MelsecError::Protocol(format!(
                    "PLC returned end code: 0x{:04X}",
                    end_code
                )));
            }
            return Ok(());
        }
        Ok(())
    }

    /// Convenience: build and execute a write-bits request using the client's stored ConnectionTarget.
    /// `values` are bits to write. By default this function packs two points into one byte
    /// using the device mapping: bit7 -> point0, bit3 -> point1.
    /// Returns an error if the client has no target set.
    pub async fn write_bits_for(
        &mut self,
        device: &str,
        address: u32,
        values: &[bool],
    ) -> Result<(), MelsecError> {
        let target = self.ensure_target()?;
        // build request_data: command(2 BE) + subcommand(2 BE) + start_addr(3 LE) + device_code(1) + count(2 LE) + data(bytes)
        use crate::mc4e::{MC_CMD_WRITE_BIT, MC_SUBCMD_Q_BIT};
        let mut req_data: Vec<u8> = Vec::new();
        req_data.extend_from_slice(&MC_CMD_WRITE_BIT.to_be_bytes());
        req_data.extend_from_slice(&MC_SUBCMD_Q_BIT.to_be_bytes());
        req_data.push((address & 0xFF) as u8);
        req_data.push(((address >> 8) & 0xFF) as u8);
        req_data.push(((address >> 16) & 0xFF) as u8);
        let dev_code = DeviceCode::from_name(device)?;
        req_data.push(dev_code);
        let count = values.len() as u16;
        req_data.extend_from_slice(&count.to_le_bytes());
        // Pack bits: two points per byte. Mapping within byte: bit7 -> point0, bit3 -> point1.
        // For i=0 -> point0 in byte0 (bit7), i=1 -> point1 in byte0 (bit3), i=2 -> point0 in byte1, ...
        let mut i = 0usize;
        while i < values.len() {
            let mut b: u8 = 0;
            if values[i] {
                b |= 0x10;
            } // bit4 -> point0
            if i + 1 < values.len() && values[i + 1] {
                b |= 0x01;
            } // bit0 -> point1
            req_data.push(b);
            i += 2;
        }

    let req = McRequest::new(req_data, target.access_route, target.monitor_timer);
        // send raw then recv to capture the raw response for debugging/inspection
        let mut req = req;
        if req.serial_number.is_none() && req.subheader == crate::mc4e::MC4E_SUBHEADER_REQUEST {
            req.serial_number = Some(self.alloc_serial());
        }
        let payload = req.build_payload();
        let payload_hex = payload
            .iter()
            .map(|b| format!("{:02X}", b))
            .collect::<Vec<_>>()
            .join(" ");
        println!("[MC SEND RAW] payload: {}", payload_hex);
        // send
        self.send_raw(&payload).await?;
        // receive raw reply and print it (this is the raw MC3E frame)
        let resp = self.recv_raw().await?;
        let raw_hex = resp
            .iter()
            .map(|b| format!("{:02X}", b))
            .collect::<Vec<_>>()
            .join(" ");
        println!("[MC RECV RAW after write_bits_for] {}", raw_hex);

        // now process the response similarly to fetch_and_extract (no 2-byte length prefix handling)
    let frame = parse_mc_payload(&resp)?;
        // If we expected an MC4E serial, validate it here as well
        if let Some(expected) = req.serial_number {
            if let Some(got) = frame.serial_number {
                if got != expected {
                    return Err(MelsecError::Protocol(format!(
                        "serial mismatch: expected {}, got {}",
                        expected, got
                    )));
                }
            } else {
                return Err(MelsecError::Protocol("response missing MC4E serial".into()));
            }
        }
        // Treat only 0x0000 as success here; parser fixes ensure end_code is read correctly.
        if let Some(code) = frame.end_code {
            if code != 0x0000 {
                return Err(MelsecError::Protocol(format!(
                    "PLC returned end code: 0x{:04X}",
                    code
                )));
            }
            return Ok(());
        }
        if frame.has_end_code {
            if frame.data.len() < 2 {
                return Err(MelsecError::Protocol("response missing end code".into()));
            }
            let end_code = u16::from_le_bytes([frame.data[0], frame.data[1]]);
            if end_code != 0x0000 {
                return Err(MelsecError::Protocol(format!(
                    "PLC returned end code: 0x{:04X}",
                    end_code
                )));
            }
            return Ok(());
        }
        Ok(())
    }

    pub async fn connect_with_sled(
        addr: &str,
        db_path: &str,
        timeout_dur: Duration,
    ) -> Result<Self, MelsecError> {
        sled_cache::open_sled_db(db_path)?;
        Self::connect_with_timeout(addr, timeout_dur).await
    }

    pub fn sled_put(key: &str, value: &str) -> Result<(), MelsecError> {
        sled_cache::sled_put(key, value)
    }
    pub fn sled_remove(key: &str) -> Result<(), MelsecError> {
        sled_cache::sled_remove(key)
    }
    pub fn sled_list() -> Result<Vec<(String, String)>, MelsecError> {
        sled_cache::sled_list()
    }

    /// Start a tokio-based sled watcher that refreshes the in-memory cache every
    /// `interval_secs` seconds. Returns a `SledWatcher` which can be stopped.
    pub async fn start_sled_watcher(
        &self,
        interval_secs: u64,
    ) -> Result<crate::sled_cache::SledWatcher, MelsecError> {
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

/// Try to extract a single complete payload
/// from the accumulator buffer `acc`. If a complete payload is found, it is
/// removed from `acc` and returned as `Some(Vec<u8>)`. Otherwise returns
/// `None` and leaves `acc` unchanged.
fn try_extract_payload(acc: &mut Vec<u8>) -> Option<Vec<u8>> {
    // Simplified: expect the device to send raw MC3E/MC4E payload starting with the
    // subheader bytes (0x50/0xD0 for MC3E, 0x54/0xD4 handled in parser). If the
    // accumulator begins with a subheader and the parser accepts the buffer as a
    // complete frame, drain and return the payload.
    if acc.len() >= 3
        && (acc[0] == 0x50 || acc[0] == 0xD0)
        && acc[1] == 0x00
    && parse_mc_payload(acc).is_ok()
    {
        let payload = std::mem::take(acc);
        return Some(payload);
    }

    None
}

impl StreamParser {
    pub async fn next_frame(&mut self) -> Result<Vec<u8>, MelsecError> {
        let per_read = Duration::from_millis(500);
        let start = Instant::now();
        loop {
            // If a payload is already available in the accumulator, return it.
            if let Some(payload) = try_extract_payload(&mut self.acc) {
                return Ok(payload);
            }
            if start.elapsed() >= self.timeout {
                break;
            }
            let mut tmp = vec![0u8; 4096];
            match timeout(per_read, AsyncReadExt::read(&mut self.stream, &mut tmp)).await {
                Ok(Ok(0)) => break,
                Ok(Ok(n)) => {
                    tmp.truncate(n);
                    let hex = tmp
                        .iter()
                        .map(|b| format!("{:02X}", b))
                        .collect::<Vec<_>>()
                        .join(" ");
                    println!("[STREAM PARSER DEBUG] read {} bytes: {}", n, hex);
                    self.acc.extend_from_slice(&tmp);
                    continue;
                }
                Ok(Err(e)) => return Err(MelsecError::Io(e)),
                Err(_) => continue,
            }
        }
        Err(MelsecError::Protocol(format!(
            "stream parser timeout or incomplete frame (acc_len={})",
            self.acc.len()
        )))
    }
}

impl MelsecClient {
    pub fn into_stream_parser(self) -> StreamParser {
        panic!("into_stream_parser is not supported when background reader is active")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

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
    let req = McRequest::for_read_words_with_target(&target, "D", 0, 2).unwrap();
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
    let req = McRequest::for_read_bits_with_target(&target, "M", 10, 3).unwrap();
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
            // Pad to 13 bytes so the parser will treat the frame as having a subheader
            // (the parser checks for >=13 bytes to select the subheader+access_route branch).
            let resp_payload = vec![
                0x50, 0x00, 0x00, 0xFF, 0xFF, 0x03, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00,
            ];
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

    #[tokio::test]
    async fn test_write_bits_flow() {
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
            let resp_payload = vec![
                0x50, 0x00, 0x00, 0xFF, 0xFF, 0x03, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00,
            ];
            socket.write_all(&resp_payload).await.unwrap();
        });

        let mut client = MelsecClient::connect(&format!("{}", addr)).await.unwrap();
        let target = crate::endpoint::ConnectionTarget::direct(format!("{}", addr));
        client.set_target(target);
        // Write three bits to address 1000
        let values = vec![true, false, true];
        client.write_bits_for("M", 1000u32, &values).await.unwrap();

        server.await.unwrap();
    }
}
