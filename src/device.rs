use once_cell::sync::Lazy;
use std::collections::HashMap;
use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum DeviceType {
    Bit,
    Word,
    DoubleWord,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum NumberBase {
    Decimal,  // 10進数
    Hexadecimal,  // 16進数
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum PLCSeries {
    Q,
    R,
}
// DeviceCode and lookup tables are generated at build time. See build.rs.
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/device_code_gen.rs"));

// デバイス定義
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Device {
    pub category: DeviceType, // ビットデバイスかワードデバイスか
    pub base: NumberBase, // 表記が10進数or16進数
    pub device_code: DeviceCode, // デバイスコード
    pub description: &'static str, // 説明
    /// Which PLC series this device is supported on (e.g. [PLCSeries::Q], [PLCSeries::R], or [PLCSeries::Q, PLCSeries::R]).
    /// Stored as a static slice of `PLCSeries` to make future extension type-safe.
    pub supported_series: &'static [PLCSeries],
}
impl Device {
    /// Get the device symbol as a &str.
    pub fn symbol_str(&self) -> &'static str {
        self.device_code.as_str()
    }
    pub fn device_code_q(&self) -> u8 {
        self.device_code as u8
    }
    pub fn device_code_r(&self) -> u16 {
        self.device_code as u16
    }
}

// Parse device name -> DeviceCode and convenience conversion
impl DeviceCode {
    /// Parse a human device name into a `DeviceCode`. This consults any sled
    /// override and then maps to a known `DeviceCode`.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(name: &str) -> Result<DeviceCode, crate::error::MelsecError> {
        // Check sled overrides first (returns raw u8 if present).
        if let Some(b) = crate::sled_cache::lookup_device_code_in_sled(name) {
            return DeviceCode::try_from(b);
        }
        // Otherwise consult the static mapping table.
        let key = name.to_uppercase();
        match CODE_BY_NAME.get(key.as_str()) {
            Some(&code) => Ok(code),
            None => Err(crate::error::MelsecError::Protocol(format!("unknown device: {}", name)))
        }
    }

    /// Backwards-compatible helper: return numeric u8 code for a device name.
    pub fn from_name(name: &str) -> Result<u8, crate::error::MelsecError> {
        let dc = DeviceCode::from_str(name)?;
        Ok(dc as u8)
    }
}

impl std::str::FromStr for DeviceCode {
    type Err = crate::error::MelsecError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        DeviceCode::from_str(s)
    }
}

include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/devices_gen.rs"));

pub fn get_q_devices() -> Vec<Device> {
    DEVICES.iter().filter(|d| d.supported_series.contains(&PLCSeries::Q)).cloned().collect()
}

pub fn get_r_devices() -> Vec<Device> {
    DEVICES.iter().filter(|d| d.supported_series.contains(&PLCSeries::R)).cloned().collect()
}


/// Map from symbol string to Device reference for O(1) lookup.
static DEVICE_BY_SYMBOL: Lazy<HashMap<&'static str, &'static Device>> = Lazy::new(|| {
    let mut m = HashMap::new();
    for d in DEVICES.iter() {
        m.insert(d.symbol_str(), d);
    }
    m
});

/// Map from numeric device code (u8) to Device reference for O(1) lookup.
static DEVICE_BY_CODE: Lazy<HashMap<u8, &'static Device>> = Lazy::new(|| {
    let mut m = HashMap::new();
    for d in DEVICES.iter() {
        m.insert(d.device_code as u8, d);
    }
    m
});

/// Lookup device by its symbol (e.g. "D", "M").
pub fn device_by_symbol(sym: &str) -> Option<&'static Device> { DEVICE_BY_SYMBOL.get(sym).copied() }

/// Lookup device by numeric code (u8).
pub fn device_by_code(code: u8) -> Option<&'static Device> { DEVICE_BY_CODE.get(&code).copied() }

