use crate::error::MelsecError;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum DeviceType {
    Bit,
    Word,
    DoubleWord,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum NumberBase {
    Decimal,     // 10進数
    Hexadecimal, // 16進数
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum PLCSeries {
    Q,
    R,
}
// DeviceCode and lookup tables are generated at build time. See build.rs.
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/device_code_gen.rs"
));

// デバイス定義
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Device {
    pub category: DeviceType,      // ビットデバイスかワードデバイスか
    pub base: NumberBase,          // 表記が10進数or16進数
    pub device_code: DeviceCode,   // デバイスコード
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
            None => Err(crate::error::MelsecError::Protocol(format!(
                "unknown device: {}",
                name
            ))),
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
    DEVICES
        .iter()
        .filter(|d| d.supported_series.contains(&PLCSeries::Q))
        .cloned()
        .collect()
}

pub fn get_r_devices() -> Vec<Device> {
    DEVICES
        .iter()
        .filter(|d| d.supported_series.contains(&PLCSeries::R))
        .cloned()
        .collect()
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
pub fn device_by_symbol(sym: &str) -> Option<&'static Device> {
    DEVICE_BY_SYMBOL.get(sym).copied()
}

/// Lookup device by numeric code (u8).
pub fn device_by_code(code: u8) -> Option<&'static Device> {
    DEVICE_BY_CODE.get(&code).copied()
}

/// Parse a combined device string like "D100" or "W1FFF" into a `&Device` and a
/// numeric address (u32). The parsing uses the `Device::base` (Decimal/Hexadecimal)
/// defined for the device to decide the numeric base for the address portion.
///
/// Rules:
/// - Leading ASCII letters form the device symbol (e.g. "D", "TS", "LTN").
/// - The remainder is interpreted as the numeric address using the device's base.
/// - Whitespace around the input is ignored. Letters are case-insensitive.
/// - Validates resulting address fits within 3 bytes (0..=0xFFFFFF) as MC3E start-address.
pub fn parse_device_and_address(s: &str) -> Result<(&'static Device, u32), MelsecError> {
    let s = s.trim();
    if s.is_empty() {
        return Err(MelsecError::Protocol("empty device string".to_string()));
    }
    // Uppercase for symbol matching, but keep numeric part as-is for radix parsing
    let up = s.to_uppercase();
    let mut chars = up.chars();
    let mut sym_len = 0usize;
    for c in chars.by_ref() {
        if c.is_ascii_alphabetic() {
            sym_len += c.len_utf8();
        } else {
            break;
        }
    }
    // If no symbol letters found, error
    if sym_len == 0 {
        return Err(MelsecError::Protocol(format!(
            "invalid device string: {}",
            s
        )));
    }
    let symbol = &up[..sym_len];
    let num_part = s[s
        .char_indices()
        .nth(sym_len)
        .map(|(byte_idx, _)| byte_idx)
        .unwrap_or(s.len())..]
        .trim();
    if num_part.is_empty() {
        return Err(MelsecError::Protocol(format!(
            "missing numeric address in device string: {}",
            s
        )));
    }

    let device = device_by_symbol(symbol)
        .ok_or_else(|| MelsecError::Protocol(format!("unknown device symbol: {}", symbol)))?;

    let addr_res = match device.base {
        NumberBase::Decimal => num_part.parse::<u32>(),
        NumberBase::Hexadecimal => u32::from_str_radix(num_part, 16),
    };
    let addr = addr_res.map_err(|_| {
        MelsecError::Protocol(format!(
            "invalid numeric address '{}' for device {}",
            num_part, symbol
        ))
    })?;
    // MC3E start address is 3 bytes little-endian (max 0xFFFFFF)
    if addr > 0xFFFFFF {
        return Err(MelsecError::Protocol(format!(
            "address out of range (max 0xFFFFFF): {}",
            addr
        )));
    }
    Ok((device, addr))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_decimal_device() {
        let (dev, addr) = parse_device_and_address("D100").expect("parse D100");
        assert_eq!(dev.symbol_str(), "D");
        assert_eq!(addr, 100u32);
    }

    #[test]
    fn test_parse_hex_device() {
        let (dev, addr) = parse_device_and_address("W1FFF").expect("parse W1FFF");
        assert_eq!(dev.symbol_str(), "W");
        assert_eq!(addr, 0x1FFFu32);
    }

    #[test]
    fn test_parse_invalid_symbol() {
        assert!(parse_device_and_address("QZZZ").is_err());
    }
}
