use std::collections::HashMap;

pub type DeviceKey = u8; // numeric device code (from melsec_mc devices.toml)
pub type Word = u16;

#[derive(Debug, Default)]
pub struct DeviceMap {
    inner: HashMap<DeviceKey, Vec<Word>>,
}

impl DeviceMap {
    pub fn new() -> Self {
        Self { inner: HashMap::new() }
    }

    pub fn set_words(&mut self, key: &str, addr: usize, words: &[Word]) {
        // key may be a device symbol like "D", a combined string like "D100",
        // or a numeric literal like "0xA8"/"168". Resolve to numeric device code
        // using the main crate's device helpers where possible.
        if let Some(ov) = melsec_mc::device_registry::DeviceRegistry::get_override_by_symbol(key) {
            if let Ok(v) = u8::try_from(ov.code) {
                let vec = self.inner.entry(v).or_insert_with(Vec::new);
                if vec.len() < addr + words.len() {
                    vec.resize(addr + words.len(), 0);
                }
                vec[addr..addr + words.len()].copy_from_slice(words);
                return;
            }
        }

        let code = if let Ok((dev, _addr)) = melsec_mc::device::parse_device_and_address(key) {
            dev.device_code_q()
        } else if let Some(dev) = melsec_mc::device::device_by_symbol(key) {
            dev.device_code_q()
        } else if key.starts_with("0x") || key.starts_with("0X") {
            u8::from_str_radix(&key[2..], 16).unwrap_or(0u8)
        } else {
            key.parse::<u8>().unwrap_or(0u8)
        };

        let vec = self.inner.entry(code).or_insert_with(Vec::new);
        if vec.len() < addr + words.len() {
            vec.resize(addr + words.len(), 0);
        }
        vec[addr..addr + words.len()].copy_from_slice(words);
    }

    pub fn get_words(&self, key: &str, addr: usize, count: usize) -> Vec<Word> {
        let code = if let Some(ov) = melsec_mc::device_registry::DeviceRegistry::get_override_by_symbol(key) {
            u8::try_from(ov.code).unwrap_or(0u8)
        } else if let Ok((dev, _addr)) = melsec_mc::device::parse_device_and_address(key) {
            dev.device_code_q()
        } else if let Some(dev) = melsec_mc::device::device_by_symbol(key) {
            dev.device_code_q()
        } else if key.starts_with("0x") || key.starts_with("0X") {
            u8::from_str_radix(&key[2..], 16).unwrap_or(0u8)
        } else {
            key.parse::<u8>().unwrap_or(0u8)
        };

        match self.inner.get(&code) {
            Some(vec) => {
                let mut out = Vec::with_capacity(count);
                for i in 0..count {
                    out.push(*vec.get(addr + i).unwrap_or(&0));
                }
                out
            }
            None => vec![0; count],
        }
    }

    /// Clear all stored device words (management helper)
    pub fn clear(&mut self) {
        self.inner.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn set_get_words_roundtrip() {
        let mut dm = DeviceMap::new();
        dm.set_words("D", 0, &[0x1234u16, 0x5678u16]);
        let got = dm.get_words("D", 0, 2);
        assert_eq!(got, vec![0x1234u16, 0x5678u16]);
    }
}
