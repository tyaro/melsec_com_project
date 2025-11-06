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
    for d in &rf.devices {
        let sym: &'static str = Box::leak(d.symbol.clone().into_boxed_str());
        let code_u8 = u8::try_from(d.code).expect("device code out of range in devices.toml");
        m.insert(sym, DeviceCode(code_u8));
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

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(name: &str) -> Result<Self, crate::error::MelsecError> {
        CODE_BY_NAME.get(name).copied().ok_or_else(|| crate::error::MelsecError::Protocol(format!("unknown device: {name}")))
    }

    pub fn from_name(name: &str) -> Result<u8, crate::error::MelsecError> {
        Ok(name.parse::<Self>()?.0)
    }
}

impl std::str::FromStr for DeviceCode {
    type Err = crate::error::MelsecError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_str(s)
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
    let c = Self(v);
        if NAME_BY_CODE.contains_key(&c) {
            Ok(c)
        } else {
            Err(crate::error::MelsecError::Protocol(format!("unknown device code: 0x{v:02X}")))
        }
    }
}
