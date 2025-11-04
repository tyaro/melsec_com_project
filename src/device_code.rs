#[repr(transparent)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct DeviceCode(pub u8);

#[derive(serde::Deserialize)]
struct RawFile {
    #[serde(rename = "device")]
    devices: Vec<RawDevice>,
}

#[derive(serde::Deserialize)]
struct RawDevice {
    symbol: String,
    code: u32,
}

static CODE_BY_NAME: once_cell::sync::Lazy<std::collections::HashMap<&'static str, DeviceCode>> = once_cell::sync::Lazy::new(|| {
    let s = include_str!("./devices.toml");
    let rf: RawFile = toml::from_str(s).expect("failed to parse devices.toml at compile time");
    let mut m = std::collections::HashMap::new();
    for d in rf.devices.iter() {
        let sym: &'static str = Box::leak(d.symbol.clone().into_boxed_str());
        m.insert(sym, DeviceCode(d.code as u8));
    }
    m
});

static NAME_BY_CODE: once_cell::sync::Lazy<std::collections::HashMap<DeviceCode, &'static str>> = once_cell::sync::Lazy::new(|| {
    let mut m = std::collections::HashMap::with_capacity(CODE_BY_NAME.len());
    for (k, &v) in CODE_BY_NAME.iter() {
        m.insert(v, *k);
    }
    m
});

impl DeviceCode {
    pub fn as_str(&self) -> &'static str {
        NAME_BY_CODE.get(self).copied().unwrap_or("UNKNOWN")
    }

    pub fn from_str(name: &str) -> Result<DeviceCode, crate::error::MelsecError> {
        CODE_BY_NAME.get(name).copied().ok_or_else(|| crate::error::MelsecError::Protocol(format!("unknown device: {}", name)))
    }

    pub fn from_name(name: &str) -> Result<u8, crate::error::MelsecError> {
        Ok(DeviceCode::from_str(name)?.0)
    }
}

impl From<DeviceCode> for u8 {
    fn from(dc: DeviceCode) -> Self {
        dc.0
    }
}

impl TryFrom<u8> for DeviceCode {
    type Error = crate::error::MelsecError;
    fn try_from(v: u8) -> Result<Self, Self::Error> {
        let c = DeviceCode(v);
        if NAME_BY_CODE.contains_key(&c) {
            Ok(c)
        } else {
            Err(crate::error::MelsecError::Protocol(format!("unknown device code: 0x{:02X}", v)))
        }
    }
}
