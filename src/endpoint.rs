/// Represents a connection target (PLC endpoint) including address, access route and monitor timer.
#[derive(Clone, Debug)]
pub struct ConnectionTarget {
    /// TCP/UDP address as "host:port"
    pub addr: String,
    /// MC3E access route (5 bytes)
    pub access_route: [u8;5],
    /// monitoring timer to include in requests
    pub monitor_timer: u16,
    /// subheader to use for requests (usually [0x50, 0x00])
    pub subheader: [u8;2],
}

impl ConnectionTarget {
    /// Create a new ConnectionTarget with full options.
    pub fn new(addr: impl Into<String>, access_route: [u8;5], monitor_timer: u16) -> Self {
        Self { addr: addr.into(), access_route, monitor_timer, subheader: [0x50, 0x00] }
    }

    /// Create a ConnectionTarget from access-route components.
    ///
    /// access-route format (5 bytes):
    /// - station (1 byte)
    /// - network (1 byte)
    /// - destination unit IO number (2 bytes, little-endian)
    /// - destination unit station (1 byte)
    pub fn from_parts(
        addr: impl Into<String>,
        station: u8,
        network: u8,
        unit_io: u16,
        unit_station: u8,
        monitor_timer: u16,
    ) -> Self {
        let ar = [station, network, (unit_io & 0xFF) as u8, ((unit_io >> 8) & 0xFF) as u8, unit_station];
        Self { addr: addr.into(), access_route: ar, monitor_timer, subheader: [0x50, 0x00] }
    }

    /// Create a direct-connection target using common access-route [0x00,0xFF,0xFF,0x03,0x00]
    pub fn direct(addr: impl Into<String>) -> Self {
        Self { addr: addr.into(), access_route: [0x00,0xFF,0xFF,0x03,0x00], monitor_timer: 0, subheader: [0x50, 0x00] }
    }

    /// Create a simple local target that uses zeroed access route (some devices expect this)
    pub fn local(addr: impl Into<String>) -> Self {
        Self { addr: addr.into(), access_route: [0,0,0,0,0], monitor_timer: 0, subheader: [0x50, 0x00] }
    }
}
