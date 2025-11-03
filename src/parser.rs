use crate::error::MelsecError;
use crate::response::McResponse;

/// Parse an MC payload (MC3E / MC4E). Payload is the raw MC payload (subheader + body).
///
/// This parser previously targeted MC3E; it now accepts MC4E-style subheaders (0x4E) and
/// handles them using the same header layout where applicable. If MC4E requires different
/// field offsets in the future, this function should be split into explicit MC3E/MC4E handlers.
pub fn parse_mc_payload(payload: &[u8]) -> Result<McResponse, MelsecError> {
    if payload.len() < 2 {
        return Err(MelsecError::Protocol("payload too short".into()));
    }
    let subheader = [payload[0], payload[1]];

    // Handle MC3E frames (subheader 0x50 / 0xD0) with 11-byte header layout
    if payload.len() >= 11 && (payload[0] == 0x50 || payload[0] == 0xD0) {
        let mut access_route = [0u8; 5];
        access_route.copy_from_slice(&payload[2..7]);
        let data_len_bytes = u16::from_le_bytes([payload[7], payload[8]]) as usize;
        let end_code_val = if payload.len() >= 11 {
            u16::from_le_bytes([payload[9], payload[10]])
        } else {
            0
        };
        let header_len = 11usize;
        if data_len_bytes < 2 {
            return Err(MelsecError::Protocol(format!(
                "MC3E invalid data_len (must be >=2): {}",
                data_len_bytes
            )));
        }
        let data_bytes = data_len_bytes - 2;
        if payload.len() >= header_len + data_bytes {
            let data = if data_bytes > 0 {
                payload[header_len..header_len + data_bytes].to_vec()
            } else {
                Vec::new()
            };
            return Ok(McResponse {
                subheader,
                access_route,
                request_data_len: data_len_bytes as u16,
                data,
                end_code: Some(end_code_val),
                has_end_code: true,
                serial_number: None,
            });
        } else if end_code_val == 0x0000 {
            let data = if payload.len() > header_len {
                payload[header_len..].to_vec()
            } else {
                Vec::new()
            };
            return Ok(McResponse {
                subheader,
                access_route,
                request_data_len: data_len_bytes as u16,
                data,
                end_code: Some(end_code_val),
                has_end_code: true,
                serial_number: None,
            });
        } else {
            return Err(MelsecError::Protocol(format!(
                "MC payload length mismatch: have {} bytes, expected header+{}",
                payload.len(),
                data_bytes
            )));
        }
    }

    // Handle MC4E frames (subheader 0x54 0x00). Layout: [subheader(2)] [serial(2)] [00 00(2)] [access_route(5)] [data_len(2)] [end_code(2)] ...
    if payload.len() >= 15 && payload[0] == 0x54 {
        // parse serial number (little-endian)
        let serial = u16::from_le_bytes([payload[2], payload[3]]);
        // fixed bytes at payload[4..6] expected to be 0x00 0x00; ignore but can validate
        let mut access_route = [0u8; 5];
        access_route.copy_from_slice(&payload[6..11]);
        let data_len_bytes = u16::from_le_bytes([payload[11], payload[12]]) as usize;
        let end_code_val = if payload.len() >= 15 {
            u16::from_le_bytes([payload[13], payload[14]])
        } else {
            0
        };
        let header_len = 15usize;
        if data_len_bytes < 2 {
            return Err(MelsecError::Protocol(format!(
                "MC4E invalid data_len (must be >=2): {}",
                data_len_bytes
            )));
        }
        let data_bytes = data_len_bytes - 2;
        // If we have enough bytes for the declared data or the end_code indicates the
        // device truncated the frame but returned success (0x0000), accept the available
        // data. Otherwise fail with a length-mismatch error.
        if payload.len() >= header_len + data_bytes || end_code_val == 0x0000 {
            let data = if payload.len() >= header_len {
                payload[header_len..std::cmp::min(payload.len(), header_len + data_bytes)].to_vec()
            } else {
                Vec::new()
            };
            return Ok(McResponse {
                subheader,
                access_route,
                request_data_len: data_len_bytes as u16,
                data,
                end_code: Some(end_code_val),
                has_end_code: true,
                serial_number: Some(serial),
            });
        }
        return Err(MelsecError::Protocol(format!(
            "MC4E payload length mismatch: have {} bytes, expected header+{}",
            payload.len(),
            data_bytes
        )));
    }

    if payload.len() >= 9 {
        let mut access_route = [0u8; 5];
        access_route.copy_from_slice(&payload[0..5]);
        let data_len_bytes = u16::from_le_bytes([payload[5], payload[6]]) as usize;
        if data_len_bytes >= 2 {
            let end_code_val = u16::from_le_bytes([payload[7], payload[8]]);
            let header_len = 9usize;
            let data_bytes = data_len_bytes - 2;
            let resp_subheader = [0xD0u8, 0x00u8];
            if payload.len() >= header_len + data_bytes || end_code_val == 0x0000 {
                let data = if payload.len() >= header_len {
                    payload[header_len..std::cmp::min(payload.len(), header_len + data_bytes)]
                        .to_vec()
                } else {
                    Vec::new()
                };
                return Ok(McResponse {
                    subheader: resp_subheader,
                    access_route,
                    request_data_len: data_len_bytes as u16,
                    data,
                    end_code: Some(end_code_val),
                    has_end_code: true,
                    serial_number: None,
                });
            }
        }
    }

    let data = if payload.len() > 2 { payload[2..].to_vec() } else { Vec::new() };
    Ok(McResponse {
        subheader,
        access_route: [0u8; 5],
        request_data_len: data.len() as u16,
        data,
        end_code: None,
        has_end_code: false,
        serial_number: None,
    })
}

// NOTE: the old `parse_mc3e_payload` compatibility wrapper was removed. Use
// `parse_mc_payload` directly.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_simple() {
        let p = vec![0x50, 0x00, 0x00, 0x00];
        let r = parse_mc_payload(&p).unwrap();
        assert_eq!(r.subheader, [0x50, 0x00]);
    }
}
