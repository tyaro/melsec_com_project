use crate::error::MelsecError;
use crate::parser::parse_mc_payload;
use crate::request::McRequest;
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::time::timeout;

/// Lightweight UDP-based client with similar convenience methods to `transport::MelsecClient`.
pub struct MelsecUdpClient {
    socket: UdpSocket,
    peer: String,
    timeout: Duration,
    target: Option<crate::endpoint::ConnectionTarget>,
}

impl MelsecUdpClient {
    /// Create and bind a UDP socket and associate it with the target's addr.
    pub async fn connect_with_target(
        target: &crate::endpoint::ConnectionTarget,
        timeout_dur: Duration,
    ) -> Result<Self, MelsecError> {
        // Bind ephemeral local port
        match timeout(timeout_dur, UdpSocket::bind("0.0.0.0:0")).await {
            Ok(Ok(sock)) => Ok(Self {
                socket: sock,
                peer: target.addr.clone(),
                timeout: timeout_dur,
                target: Some(target.clone()),
            }),
            Ok(Err(e)) => Err(MelsecError::Io(e)),
            Err(_) => Err(MelsecError::Timeout),
        }
    }

    fn ensure_target(&self) -> Result<&crate::endpoint::ConnectionTarget, MelsecError> {
        self.target.as_ref().ok_or(MelsecError::NoTarget)
    }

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

    async fn send_and_recv(&mut self, payload: &[u8]) -> Result<Vec<u8>, MelsecError> {
        // send
        let hex_tx = payload
            .iter()
            .map(|b| format!("{:02X}", b))
            .collect::<Vec<_>>()
            .join(" ");
        println!("[UDP SEND RAW -> {}] {}", &self.peer, hex_tx);
        match timeout(self.timeout, self.socket.send_to(payload, &self.peer)).await {
            Ok(Ok(_)) => {}
            Ok(Err(e)) => return Err(MelsecError::Io(e)),
            Err(_) => return Err(MelsecError::Timeout),
        }
        // recv
        let mut buf = vec![0u8; 8192];
        match timeout(self.timeout, self.socket.recv_from(&mut buf)).await {
            Ok(Ok((n, peer))) => {
                buf.truncate(n);
                let hex_rx = buf
                    .iter()
                    .map(|b| format!("{:02X}", b))
                    .collect::<Vec<_>>()
                    .join(" ");
                println!("[UDP RECV RAW <- {}] {}", peer, hex_rx);
                Ok(buf)
            }
            Ok(Err(e)) => Err(MelsecError::Io(e)),
            Err(_) => Err(MelsecError::Timeout),
        }
    }

    pub async fn read_words(
        &mut self,
        req: McRequest,
        count: u16,
    ) -> Result<Vec<u16>, MelsecError> {
        let payload = req.build_payload();
        let resp = self.send_and_recv(&payload).await?;
    let frame = parse_mc_payload(&resp)?;
        if let Some(code) = frame.end_code {
            if code != 0 {
                return Err(MelsecError::Protocol(format!(
                    "PLC returned end code: 0x{:04X}",
                    code
                )));
            }
        }
        let data = if frame.has_end_code {
            if frame.data.len() < 2 {
                return Err(MelsecError::Protocol("response missing end code".into()));
            }
            frame.data[2..].to_vec()
        } else {
            frame.data
        };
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

    pub async fn read_bits(
        &mut self,
        req: McRequest,
        count: u16,
    ) -> Result<Vec<bool>, MelsecError> {
        let payload = req.build_payload();
        let resp = self.send_and_recv(&payload).await?;
    let frame = parse_mc_payload(&resp)?;
        if let Some(code) = frame.end_code {
            if code != 0 {
                return Err(MelsecError::Protocol(format!(
                    "PLC returned end code: 0x{:04X}",
                    code
                )));
            }
        }
        let data = if frame.has_end_code {
            if frame.data.len() < 2 {
                return Err(MelsecError::Protocol("response missing end code".into()));
            }
            frame.data[2..].to_vec()
        } else {
            frame.data
        };
        // First try: 1 byte per point
        if data.len() >= count as usize {
            return Ok((0..count as usize).map(|i| data[i] != 0x00).collect());
        }
        // Second try: packed 2 points per byte
        if data.len() * 2 >= count as usize {
            let mut out = Vec::with_capacity(count as usize);
            for i in 0..count as usize {
                let byte_index = i / 2;
                let is_first = (i % 2) == 0;
                let b = data[byte_index];
                if is_first {
                    out.push((b & 0x10) != 0);
                } else {
                    out.push((b & 0x01) != 0);
                }
            }
            return Ok(out);
        }
        Err(MelsecError::Protocol(format!(
            "bit response too short: {} < {}",
            data.len(),
            count
        )))
    }

    /// Convenience write helpers similar to `MelsecClient`.
    pub async fn write_words_for(
        &mut self,
        device: &str,
        address: u32,
        values: &[u16],
    ) -> Result<(), MelsecError> {
        let target = self.ensure_target()?;
        let req = crate::request::McRequest::for_write_words_with_target(
            target, device, address, values,
        )?;
        let payload = req.build_payload();
        let _ = self.send_and_recv(&payload).await?; // parse/validate not strict here
        Ok(())
    }

    pub async fn write_bits_for(
        &mut self,
        device: &str,
        address: u32,
        values: &[bool],
    ) -> Result<(), MelsecError> {
        let target = self.ensure_target()?;
        let req = crate::request::McRequest::for_write_bits_with_target(
            target, device, address, values,
        )?;
        let payload = req.build_payload();
        let _ = self.send_and_recv(&payload).await?;
        Ok(())
    }
}

// Trait-based transport impl removed; use the enum adapter `Transport` instead.
