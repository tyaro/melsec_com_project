/// Structured representation of an MC3E response (parsed reply payload).
///
/// This mirrors the previous `Mc3eFrame` shape but provides a clearer
/// name for response frames. A compatibility type alias `Mc3eFrame` is also
/// provided so existing code continues to compile.
pub struct McResponse {
    pub subheader: [u8; 2],
    /// access route is returned verbatim (5 bytes)
    pub access_route: [u8; 5],
    /// data length as provided by the device (16-bit little-endian).
    pub request_data_len: u16,
    pub data: Vec<u8>,
    pub end_code: Option<u16>,
    pub has_end_code: bool,
    /// Optional serial number for MC4E frames (present when parser detects MC4E layout).
    pub serial_number: Option<u16>,
}

// Preferred new alias for frames
pub type McFrame = McResponse;

// Backwards compatibility: keep the old name but mark deprecated.
#[deprecated(note = "Use `McFrame` or `McResponse` instead")]
pub type Mc3eFrame = McResponse;

impl McResponse {
    /// Return true if response indicates success (end_code == 0 or no end_code present).
    pub fn is_success(&self) -> bool {
        match self.end_code {
            Some(code) => code == 0x0000,
            None => true,
        }
    }

    /// Return end code value if present.
    pub fn end_code_value(&self) -> Option<u16> {
        self.end_code
    }

    /// Interpret payload `data` as little-endian 16-bit words.
    /// If data length is odd, the last byte is ignored.
    pub fn data_as_words(&self) -> Vec<u16> {
        let mut out = Vec::with_capacity(self.data.len() / 2);
        for i in 0..(self.data.len() / 2) {
            let lo = self.data[i * 2] as u16;
            let hi = self.data[i * 2 + 1] as u16;
            out.push((hi << 8) | lo);
        }
        out
    }

    /// Interpret payload `data` as bits (each byte is 0x00 or non-zero), truncated to `count`.
    pub fn data_as_bits(&self, count: usize) -> Vec<bool> {
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            if i < self.data.len() {
                out.push(self.data[i] != 0x00);
            } else {
                out.push(false);
            }
        }
        out
    }
}
