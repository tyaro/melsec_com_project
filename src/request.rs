/// Represents a composed MC3E request (subheader + access route + req_len + monitor_timer + request_data).
use crate::error::MelsecError;
use crate::device::DeviceCode;
use crate::mc4e::{MC_SUBHEADER_REQUEST, MC_ACCESS_PATH_DEFAULT, MC_CMD_READ_WORD, MC_SUBCMD_Q_WORD, MC_CMD_READ_BIT, MC_SUBCMD_Q_BIT};

pub struct Mc3eRequest {
    pub subheader: [u8; 2],
    pub access_route: [u8; 5],
    pub monitor_timer: u16,
    pub request_data: Vec<u8>,
    pub serial_number: Option<u16>,
}

impl Default for Mc3eRequestBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl Mc3eRequest {
    pub fn new(request_data: Vec<u8>, access_route: [u8;5], monitor_timer: u16) -> Self {
    Self { subheader: MC_SUBHEADER_REQUEST, access_route, monitor_timer, request_data, serial_number: None }
    }

    /// Build payload (subheader + body)
    pub fn build_payload(&self) -> Vec<u8> {
        // If subheader indicates MC4E and a serial_number is present, build MC4E-style header
    if self.subheader == crate::mc4e::MC4E_SUBHEADER_REQUEST {
            let serial = self.serial_number.unwrap_or(0);
            let req_len = (2usize + self.request_data.len()) as u16; // monitor_timer + request_data
            let mut payload = Vec::with_capacity(2 + 2 + 2 + 5 + 2 + 2 + self.request_data.len());
            payload.extend_from_slice(&self.subheader); // 2
            payload.extend_from_slice(&serial.to_le_bytes()); // 2
            payload.extend_from_slice(&[0x00u8, 0x00u8]); // fixed
            payload.extend_from_slice(&self.access_route); // 5
            payload.extend_from_slice(&req_len.to_le_bytes()); // 2
            payload.extend_from_slice(&self.monitor_timer.to_le_bytes()); // 2
            payload.extend_from_slice(&self.request_data);
            return payload;
        }

        let req_len = (2usize + self.request_data.len()) as u16; // monitor_timer + request_data
        let mut payload = Vec::with_capacity(2 + 5 + 2 + 2 + self.request_data.len());
        payload.extend_from_slice(&self.subheader);
        payload.extend_from_slice(&self.access_route);
        payload.extend_from_slice(&req_len.to_le_bytes());
        payload.extend_from_slice(&self.monitor_timer.to_le_bytes());
        payload.extend_from_slice(&self.request_data);
        payload
    }

    /// Convenience constructor for a typical read-words request (D/M etc).
    /// Uses the access route usually used for direct connections: [0x00,0xFF,0xFF,0x03,0x00]
    pub fn for_read_words(device: &str, address: u32, count: u16) -> Result<Self, MelsecError> {
        // use builder for consistent construction
        let req = Mc3eRequestBuilder::new()
            .command(MC_CMD_READ_WORD)
            .subcommand(MC_SUBCMD_Q_WORD)
            .start_address(address)
            .device(device)?
            .count(count)
            .access_route(MC_ACCESS_PATH_DEFAULT)
            .monitor_timer(0)
            .build();
        Ok(req)
    }

    /// Convenience constructor for a typical read-bits request (bit devices).
    /// Uses zeroed access route for a direct connection.
    pub fn for_read_bits(device: &str, address: u32, count: u16) -> Result<Self, MelsecError> {
        let req = Mc3eRequestBuilder::new()
            .command(MC_CMD_READ_BIT)
            .subcommand(MC_SUBCMD_Q_BIT)
            .start_address(address)
            .device(device)?
            .count(count)
            .access_route([0,0,0,0,0])
            .monitor_timer(0)
            .build();
        Ok(req)
    }

    /// Variant of for_read_words that takes a ConnectionTarget to use its access_route and monitor_timer.
    pub fn for_read_words_with_target(target: &crate::endpoint::ConnectionTarget, device: &str, address: u32, count: u16) -> Result<Self, MelsecError> {
        let req = Mc3eRequestBuilder::new()
            .command(MC_CMD_READ_WORD)
            .subcommand(MC_SUBCMD_Q_WORD)
            .start_address(address)
            .device(device)?
            .count(count)
            .access_route(target.access_route)
            .monitor_timer(target.monitor_timer)
            .build();
        Ok(req)
    }

    /// Variant of for_read_bits that takes a ConnectionTarget to use its access_route and monitor_timer.
    pub fn for_read_bits_with_target(target: &crate::endpoint::ConnectionTarget, device: &str, address: u32, count: u16) -> Result<Self, MelsecError> {
        let req = Mc3eRequestBuilder::new()
            .command(MC_CMD_READ_BIT)
            .subcommand(MC_SUBCMD_Q_BIT)
            .start_address(address)
            .device(device)?
            .count(count)
            .access_route(target.access_route)
            .monitor_timer(target.monitor_timer)
            .build();
        Ok(req)
    }
}

/// A builder for MC3E requests. Use to construct request payloads incrementally.
pub struct Mc3eRequestBuilder {
    access_route: [u8;5],
    monitor_timer: u16,
    request_data: Vec<u8>,
    subheader: [u8;2],
    serial_number: Option<u16>,
}

impl Mc3eRequestBuilder {
    pub fn new() -> Self {
    Self { access_route: MC_ACCESS_PATH_DEFAULT, monitor_timer: 0, request_data: Vec::new(), subheader: MC_SUBHEADER_REQUEST, serial_number: None }
    }
    pub fn access_route(mut self, ar: [u8;5]) -> Self { self.access_route = ar; self }
    pub fn monitor_timer(mut self, t: u16) -> Self { self.monitor_timer = t; self }
    /// Set the 2-byte subheader to use in the final frame (default 0x50 0x00)
    pub fn subheader(mut self, sh: [u8;2]) -> Self { self.subheader = sh; self }

    /// Use values from a ConnectionTarget (access_route, monitor_timer, subheader)
    pub fn target(mut self, target: &crate::endpoint::ConnectionTarget) -> Self {
        self.access_route = target.access_route;
        self.monitor_timer = target.monitor_timer;
        self.subheader = target.subheader;
        self
    }

    /// Set a serial number to include in MC4E/extended request frames. If set, callers should
    /// also set `subheader([0x54,0x00])` to produce an MC4E-style frame.
    pub fn serial_number(mut self, s: u16) -> Self { self.serial_number = Some(s); self }

    /// Set the access_route using components: station(1B), network(1B), unit_io(2B little-endian), unit_station(1B)
    pub fn access_route_parts(mut self, station: u8, network: u8, unit_io: u16, unit_station: u8) -> Self {
        self.access_route = [station, network, (unit_io & 0xFF) as u8, ((unit_io >> 8) & 0xFF) as u8, unit_station];
        self
    }

    /// Set the 2-byte command (value is encoded big-endian in the frame per device expectation).
    pub fn command(mut self, cmd: u16) -> Self { self.request_data.extend_from_slice(&cmd.to_be_bytes()); self }

    /// Set the 2-byte subcommand.
    pub fn subcommand(mut self, sub: u16) -> Self { self.request_data.extend_from_slice(&sub.to_be_bytes()); self }

    /// Set start address (3 bytes little-endian as required by MC3E).
    pub fn start_address(mut self, addr: u32) -> Self {
        self.request_data.push((addr & 0xFF) as u8);
        self.request_data.push(((addr >> 8) & 0xFF) as u8);
        self.request_data.push(((addr >> 16) & 0xFF) as u8);
        self
    }

    /// Provide device by name (e.g. "D" or "M"). Returns error if unknown.
    pub fn device(mut self, name: &str) -> Result<Self, MelsecError> {
        let code = DeviceCode::from_name(name)?;
        self.request_data.push(code);
        Ok(self)
    }

    /// Append device code directly (raw value).
    pub fn device_code(mut self, code: u8) -> Self { self.request_data.push(code); self }

    /// Set the point/count (2 bytes little-endian).
    pub fn count(mut self, cnt: u16) -> Self { self.request_data.extend_from_slice(&cnt.to_le_bytes()); self }

    /// Finalize into `Mc3eRequest`.
    pub fn build(self) -> Mc3eRequest {
        // If a serial number was provided but caller left subheader as MC3E default,
        // assume they intended an MC4E-style frame and upgrade the subheader.
    let mut sub = self.subheader;
    if self.serial_number.is_some() && sub == crate::mc4e::MC_SUBHEADER_REQUEST { sub = crate::mc4e::MC4E_SUBHEADER_REQUEST; }
        Mc3eRequest { subheader: sub, access_route: self.access_route, monitor_timer: self.monitor_timer, request_data: self.request_data, serial_number: self.serial_number }
    }
}
