use crate::device::DeviceCode;
use crate::device::DeviceType;
/// Represents a composed MC3E request (subheader + access route + req_len + monitor_timer + request_data).
use crate::error::MelsecError;
use crate::mc4e::{
    MC_ACCESS_PATH_DEFAULT, MC_CMD_READ_BIT, MC_CMD_READ_WORD, MC_SUBCMD_Q_BIT, MC_SUBCMD_Q_WORD,
    MC_SUBHEADER_REQUEST,
};

pub struct McRequest {
    pub subheader: [u8; 2],
    pub access_route: [u8; 5],
    pub monitor_timer: u16,
    pub request_data: Vec<u8>,
    pub serial_number: Option<u16>,
}

// Backwards compatibility: keep previous names but mark deprecated.
#[deprecated(note = "Use `McRequest` instead")]
pub type Mc3eRequest = McRequest;

#[deprecated(note = "Use `McRequestBuilder` instead")]
pub type Mc3eRequestBuilder = McRequestBuilder;

impl Default for McRequestBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl McRequest {
    pub fn new(request_data: Vec<u8>, access_route: [u8; 5], monitor_timer: u16) -> Self {
        Self {
            subheader: MC_SUBHEADER_REQUEST,
            access_route,
            monitor_timer,
            request_data,
            serial_number: None,
        }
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
        let req = McRequestBuilder::new()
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
        let req = McRequestBuilder::new()
            .command(MC_CMD_READ_BIT)
            .subcommand(MC_SUBCMD_Q_BIT)
            .start_address(address)
            .device(device)?
            .count(count)
            .access_route([0, 0, 0, 0, 0])
            .monitor_timer(0)
            .build();
        Ok(req)
    }

    /// Variant of for_read_words that takes a ConnectionTarget to use its access_route and monitor_timer.
    pub fn for_read_words_with_target(
        target: &crate::endpoint::ConnectionTarget,
        device: &str,
        address: u32,
        count: u16,
    ) -> Result<Self, MelsecError> {
        let req = McRequestBuilder::new()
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

    /// Convenience: accept combined device+address strings like "D100" or "W1FFF".
    pub fn for_read_words_from_str(
        device_with_addr: &str,
        count: u16,
    ) -> Result<Self, MelsecError> {
        let (device, addr) = crate::device::parse_device_and_address(device_with_addr)?;
        // ensure device is a word-type
        match device.category {
            DeviceType::Word | DeviceType::DoubleWord => {}
            _ => {
                return Err(MelsecError::Protocol(format!(
                    "device {} is not a word device",
                    device.symbol_str()
                )))
            }
        }
        Self::for_read_words(device.symbol_str(), addr, count)
    }

    /// Convenience with ConnectionTarget: accept combined device+address strings.
    pub fn for_read_words_with_target_from_str(
        target: &crate::endpoint::ConnectionTarget,
        device_with_addr: &str,
        count: u16,
    ) -> Result<Self, MelsecError> {
        let (device, addr) = crate::device::parse_device_and_address(device_with_addr)?;
        match device.category {
            DeviceType::Word | DeviceType::DoubleWord => {}
            _ => {
                return Err(MelsecError::Protocol(format!(
                    "device {} is not a word device",
                    device.symbol_str()
                )))
            }
        }
        Self::for_read_words_with_target(target, device.symbol_str(), addr, count)
    }

    /// Convenience: accept combined device+address strings for bit reads like "M10" or "X1F".
    pub fn for_read_bits_from_str(device_with_addr: &str, count: u16) -> Result<Self, MelsecError> {
        let (device, addr) = crate::device::parse_device_and_address(device_with_addr)?;
        match device.category {
            DeviceType::Bit => {}
            _ => {
                return Err(MelsecError::Protocol(format!(
                    "device {} is not a bit device",
                    device.symbol_str()
                )))
            }
        }
        Self::for_read_bits(device.symbol_str(), addr, count)
    }

    /// Convenience with ConnectionTarget: accept combined device+address strings for bit reads.
    pub fn for_read_bits_with_target_from_str(
        target: &crate::endpoint::ConnectionTarget,
        device_with_addr: &str,
        count: u16,
    ) -> Result<Self, MelsecError> {
        let (device, addr) = crate::device::parse_device_and_address(device_with_addr)?;
        match device.category {
            DeviceType::Bit => {}
            _ => {
                return Err(MelsecError::Protocol(format!(
                    "device {} is not a bit device",
                    device.symbol_str()
                )))
            }
        }
        Self::for_read_bits_with_target(target, device.symbol_str(), addr, count)
    }

    /// Convenience constructor for a typical write-words request (D/M etc).
    /// `values` are written as little-endian u16 words after the count field.
    pub fn for_write_words(
        device: &str,
        address: u32,
        values: &[u16],
    ) -> Result<Self, MelsecError> {
        use crate::mc4e::{MC_CMD_WRITE_WORD, MC_SUBCMD_Q_WORD};
        let mut req_data: Vec<u8> = Vec::new();
        req_data.extend_from_slice(&MC_CMD_WRITE_WORD.to_be_bytes());
        req_data.extend_from_slice(&MC_SUBCMD_Q_WORD.to_be_bytes());
        // start address (3 bytes little-endian)
        req_data.push((address & 0xFF) as u8);
        req_data.push(((address >> 8) & 0xFF) as u8);
        req_data.push(((address >> 16) & 0xFF) as u8);
        let code = DeviceCode::from_name(device)?;
        req_data.push(code);
        let count = values.len() as u16;
        req_data.extend_from_slice(&count.to_le_bytes());
        for v in values {
            req_data.extend_from_slice(&v.to_le_bytes());
        }
        Ok(McRequest::new(req_data, MC_ACCESS_PATH_DEFAULT, 0))
    }

    /// Convenience constructor for a typical write-bits request (bit devices).
    /// `values` are packed into bytes according to the device mapping used elsewhere.
    pub fn for_write_bits(
        device: &str,
        address: u32,
        values: &[bool],
    ) -> Result<Self, MelsecError> {
        use crate::mc4e::{MC_CMD_WRITE_BIT, MC_SUBCMD_Q_BIT};
        let mut req_data: Vec<u8> = Vec::new();
        req_data.extend_from_slice(&MC_CMD_WRITE_BIT.to_be_bytes());
        req_data.extend_from_slice(&MC_SUBCMD_Q_BIT.to_be_bytes());
        // start address (3 bytes little-endian)
        req_data.push((address & 0xFF) as u8);
        req_data.push(((address >> 8) & 0xFF) as u8);
        req_data.push(((address >> 16) & 0xFF) as u8);
        let code = DeviceCode::from_name(device)?;
        req_data.push(code);
        let count = values.len() as u16;
        req_data.extend_from_slice(&count.to_le_bytes());
        // Pack two points per byte. Mapping: point0 -> bit4 (0x10), point1 -> bit0 (0x01)
        let mut i = 0usize;
        while i < values.len() {
            let mut b: u8 = 0;
            if values[i] {
                b |= 0x10;
            }
            if i + 1 < values.len() && values[i + 1] {
                b |= 0x01;
            }
            req_data.push(b);
            i += 2;
        }
        Ok(McRequest::new(req_data, MC_ACCESS_PATH_DEFAULT, 0))
    }

    /// Convenience: accept combined device+address strings like "D100" for write-words.
    pub fn for_write_words_from_str(
        device_with_addr: &str,
        values: &[u16],
    ) -> Result<Self, MelsecError> {
        let (device, addr) = crate::device::parse_device_and_address(device_with_addr)?;
        match device.category {
            DeviceType::Word | DeviceType::DoubleWord => {}
            _ => {
                return Err(MelsecError::Protocol(format!(
                    "device {} is not a word device",
                    device.symbol_str()
                )))
            }
        }
        Self::for_write_words(device.symbol_str(), addr, values)
    }

    /// Convenience: accept combined device+address strings like "M10" for write-bits.
    pub fn for_write_bits_from_str(
        device_with_addr: &str,
        values: &[bool],
    ) -> Result<Self, MelsecError> {
        let (device, addr) = crate::device::parse_device_and_address(device_with_addr)?;
        match device.category {
            DeviceType::Bit => {}
            _ => {
                return Err(MelsecError::Protocol(format!(
                    "device {} is not a bit device",
                    device.symbol_str()
                )))
            }
        }
        Self::for_write_bits(device.symbol_str(), addr, values)
    }

    /// Convenience with ConnectionTarget: build a write-words request for a target.
    pub fn for_write_words_with_target(
        target: &crate::endpoint::ConnectionTarget,
        device: &str,
        address: u32,
        values: &[u16],
    ) -> Result<Self, MelsecError> {
        use crate::mc4e::{MC_CMD_WRITE_WORD, MC_SUBCMD_Q_WORD};
        let mut req_data: Vec<u8> = Vec::new();
        req_data.extend_from_slice(&MC_CMD_WRITE_WORD.to_be_bytes());
        req_data.extend_from_slice(&MC_SUBCMD_Q_WORD.to_be_bytes());
        req_data.push((address & 0xFF) as u8);
        req_data.push(((address >> 8) & 0xFF) as u8);
        req_data.push(((address >> 16) & 0xFF) as u8);
        let code = DeviceCode::from_name(device)?;
        req_data.push(code);
        let count = values.len() as u16;
        req_data.extend_from_slice(&count.to_le_bytes());
        for v in values {
            req_data.extend_from_slice(&v.to_le_bytes());
        }
        Ok(McRequest::new(
            req_data,
            target.access_route,
            target.monitor_timer,
        ))
    }

    /// Convenience with ConnectionTarget: build a write-bits request for a target.
    pub fn for_write_bits_with_target(
        target: &crate::endpoint::ConnectionTarget,
        device: &str,
        address: u32,
        values: &[bool],
    ) -> Result<Self, MelsecError> {
        use crate::mc4e::{MC_CMD_WRITE_BIT, MC_SUBCMD_Q_BIT};
        let mut req_data: Vec<u8> = Vec::new();
        req_data.extend_from_slice(&MC_CMD_WRITE_BIT.to_be_bytes());
        req_data.extend_from_slice(&MC_SUBCMD_Q_BIT.to_be_bytes());
        req_data.push((address & 0xFF) as u8);
        req_data.push(((address >> 8) & 0xFF) as u8);
        req_data.push(((address >> 16) & 0xFF) as u8);
        let code = DeviceCode::from_name(device)?;
        req_data.push(code);
        let count = values.len() as u16;
        req_data.extend_from_slice(&count.to_le_bytes());
        let mut i = 0usize;
        while i < values.len() {
            let mut b: u8 = 0;
            if values[i] {
                b |= 0x10;
            }
            if i + 1 < values.len() && values[i + 1] {
                b |= 0x01;
            }
            req_data.push(b);
            i += 2;
        }
        Ok(McRequest::new(
            req_data,
            target.access_route,
            target.monitor_timer,
        ))
    }

    /// Variant of for_read_bits that takes a ConnectionTarget to use its access_route and monitor_timer.
    pub fn for_read_bits_with_target(
        target: &crate::endpoint::ConnectionTarget,
        device: &str,
        address: u32,
        count: u16,
    ) -> Result<Self, MelsecError> {
        let req = McRequestBuilder::new()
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

    /// Build an McRequest directly from a CommandSpec and params. If `target` is Some, use its
    /// access_route and monitor_timer; otherwise use defaults.
    pub fn from_command_spec(
        spec: &crate::command_registry::CommandSpec,
        params: &serde_json::Value,
        target: Option<&crate::endpoint::ConnectionTarget>,
    ) -> Result<Self, MelsecError> {
        let req_data = spec.build_request(params).map_err(|e| e)?;
        let (access_route, monitor_timer, subheader) = if let Some(t) = target {
            (t.access_route, t.monitor_timer, t.subheader)
        } else {
            (MC_ACCESS_PATH_DEFAULT, 0u16, MC_SUBHEADER_REQUEST)
        };
        let mut req = McRequest::new(req_data, access_route, monitor_timer);
        req.subheader = subheader;
        Ok(req)
    }
}

/// A builder for MC requests. Use to construct request payloads incrementally.
pub struct McRequestBuilder {
    access_route: [u8; 5],
    monitor_timer: u16,
    request_data: Vec<u8>,
    subheader: [u8; 2],
    serial_number: Option<u16>,
}

impl McRequestBuilder {
    pub fn new() -> Self {
        Self {
            access_route: MC_ACCESS_PATH_DEFAULT,
            monitor_timer: 0,
            request_data: Vec::new(),
            subheader: MC_SUBHEADER_REQUEST,
            serial_number: None,
        }
    }
    pub fn access_route(mut self, ar: [u8; 5]) -> Self {
        self.access_route = ar;
        self
    }
    pub fn monitor_timer(mut self, t: u16) -> Self {
        self.monitor_timer = t;
        self
    }
    /// Set the 2-byte subheader to use in the final frame (default 0x50 0x00)
    pub fn subheader(mut self, sh: [u8; 2]) -> Self {
        self.subheader = sh;
        self
    }

    /// Use values from a ConnectionTarget (access_route, monitor_timer, subheader)
    pub fn target(mut self, target: &crate::endpoint::ConnectionTarget) -> Self {
        self.access_route = target.access_route;
        self.monitor_timer = target.monitor_timer;
        self.subheader = target.subheader;
        self
    }

    /// Set a serial number to include in MC4E/extended request frames. If set, callers should
    /// also set `subheader([0x54,0x00])` to produce an MC4E-style frame.
    pub fn serial_number(mut self, s: u16) -> Self {
        self.serial_number = Some(s);
        self
    }

    /// Set the access_route using components: station(1B), network(1B), unit_io(2B little-endian), unit_station(1B)
    pub fn access_route_parts(
        mut self,
        station: u8,
        network: u8,
        unit_io: u16,
        unit_station: u8,
    ) -> Self {
        self.access_route = [
            station,
            network,
            (unit_io & 0xFF) as u8,
            ((unit_io >> 8) & 0xFF) as u8,
            unit_station,
        ];
        self
    }

    /// Set the 2-byte command (value is encoded big-endian in the frame per device expectation).
    pub fn command(mut self, cmd: u16) -> Self {
        self.request_data.extend_from_slice(&cmd.to_be_bytes());
        self
    }

    /// Set the 2-byte subcommand.
    pub fn subcommand(mut self, sub: u16) -> Self {
        self.request_data.extend_from_slice(&sub.to_be_bytes());
        self
    }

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
    pub fn device_code(mut self, code: u8) -> Self {
        self.request_data.push(code);
        self
    }

    /// Set the point/count (2 bytes little-endian).
    pub fn count(mut self, cnt: u16) -> Self {
        self.request_data.extend_from_slice(&cnt.to_le_bytes());
        self
    }

    /// Finalize into `McRequest`.
    pub fn build(self) -> McRequest {
        // If a serial number was provided but caller left subheader as MC3E default,
        // assume they intended an MC4E-style frame and upgrade the subheader.
        let mut sub = self.subheader;
        if self.serial_number.is_some() && sub == crate::mc4e::MC_SUBHEADER_REQUEST {
            sub = crate::mc4e::MC4E_SUBHEADER_REQUEST;
        }
        McRequest {
            subheader: sub,
            access_route: self.access_route,
            monitor_timer: self.monitor_timer,
            request_data: self.request_data,
            serial_number: self.serial_number,
        }
    }
}
