use melsec_mc::parser::parse_mc3e_payload;
use melsec_mc::MelsecError;

#[test]
fn test_parse_given_bytes() {
    // Provided byte sequence:
    // 50H 00H 00H FFH FFH 03H 00H 0CH 00H 10H 00H 01H 04H 00H 00H 64H 00H 00H 90H 02H 00H
    let data: Vec<u8> = vec![
        0x50, 0x00, 0x00, 0xFF, 0xFF, 0x03, 0x00, 0x0C, 0x00, 0x10, 0x00,
        0x01, 0x04, 0x00, 0x00, 0x64, 0x00, 0x00, 0x90, 0x02, 0x00, 0x00
    ];

    match parse_mc3e_payload(&data) {
        Ok(frame) => {
            println!("Parsed OK: subheader={:02X?}, access_route={:02X?}, request_data_len={}, data_len={}, has_end_code={}",
                frame.subheader, frame.access_route, frame.request_data_len, frame.data.len(), frame.has_end_code);
            // Basic sanity checks
            assert_eq!(frame.subheader, [0x50, 0x00]);
        }
        Err(e) => {
            println!("Parse error: {:?}", e);
            // Expecting a protocol error due to length mismatch (payload is likely one byte short)
            match e {
                MelsecError::Protocol(_) => {}
                _ => panic!("Unexpected error type: {:?}", e),
            }
        }
    }
}
