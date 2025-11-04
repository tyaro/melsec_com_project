// std::fs and std::path::Path were not needed in tests; keep file minimal

use tempfile::TempDir;
use melsec_mc::error_codes::{
    code_category, code_description, is_buffer_error, is_icmp_error, is_network_error,
    ErrorCategory,
};
use melsec_mc::parser::parse_mc_payload;

#[test]
fn end_code_descriptions_and_categories() {
    // Known codes
    assert_eq!(code_description(0x0000), Some("正常完了"));
    assert!(code_description(0x0054).unwrap().contains("Ethernet"));
    assert_eq!(
        code_description(0xC00F),
        Some("IPアドレスの重複が検出された")
    );

    // Category helpers
    assert_eq!(code_category(0x0000), ErrorCategory::Success);
    assert_eq!(code_category(0x0002), ErrorCategory::Addressing);
    assert!(is_network_error(0xC001));
    assert!(is_icmp_error(0xC044));

    // Buffer range checks (boundary)
    assert!(is_buffer_error(0x00A0));
    assert!(is_buffer_error(0xFFFF));

    // Unknown code
    assert_eq!(code_description(0x9999), None);
}

#[test]
fn parse_error_cases() {
    // too short payload should return Err
    let short = vec![0x50u8];
    assert!(parse_mc_payload(&short).is_err());

    // malformed header (length mismatch): craft a header claiming large data_len
    let p = vec![0x50u8, 0x00, 0, 0, 0, 0, 0x10, 0x00, 0x00, 0x00, 0x00];
    // This should either parse with empty data or return Err depending on header; ensure no panic
    let _ = parse_mc_payload(&p);
}

#[test]
fn parse_mc4e_like_payload() {
    // Craft a payload beginning with 0x54 (MC4E). Format per spec: 54 00 | serial(2) | 00 00 | access_route(5) | data_len(2) | end_code(2) | data...
    let payload: Vec<u8> = vec![
    0x54, 0x00, // subheader
    0x34, 0x12, // serial (0x1234 little-endian)
    0x00, 0x00, // fixed
    0x00, 0x00, 0x00, 0x00, 0x00, // access_route (5)
    0x04, 0x00, // data_len (4)
    0x00, 0x00, // end_code
        0x01, 0x02, // data bytes
    ];
    let r = parse_mc_payload(&payload).expect("parse MC4E payload");
    assert_eq!(r.subheader, [0x54, 0x00]);
    assert_eq!(r.serial_number, Some(0x1234));
}

#[test]
fn send_parse_bytes_dry() {
    // payload from examples/send_parse_bytes.rs (raw payload)
    let payload: Vec<u8> = vec![
        0x50, 0x00, 0x00, 0xFF, 0xFF, 0x03, 0x00, 0x0C, 0x00, 0x10, 0x00, 0x01, 0x04, 0x00, 0x00,
        0x64, 0x00, 0x00, 0x90, 0x02, 0x00,
    ];
    let res = parse_mc_payload(&payload).expect("parse should succeed");
    // basic sanity checks
    assert_eq!(res.subheader, [0x50, 0x00]);
    assert!(res.request_data_len >= 2);
}

fn hex_to_bytes(s: &str) -> Vec<u8> {
    let mut v = Vec::new();
    let mut chars = s.chars().filter(|c| !c.is_whitespace());
    while let Some(hi) = chars.next() {
        let lo = match chars.next() {
            Some(c) => c,
            None => break,
        };
        let hex = format!("{}{}", hi, lo);
        let b = u8::from_str_radix(&hex, 16).unwrap_or(0);
        v.push(b);
    }
    v
}

#[test]
fn send_udp_frame_dry() {
    let hex = "50 00 00 FF FF 03 00 0C 00 0A 00 01 04 00 00 00 00 00 A8 01 00";
    let payload = hex_to_bytes(hex);
    let res = parse_mc_payload(&payload).expect("parse should succeed");
    // expected subheader in many examples is 0x50/0x00
    assert_eq!(res.subheader, [0x50, 0x00]);
}

#[test]
fn manage_sled_demo_run() {
    // create a temporary directory for sled DB
    let td = TempDir::new().expect("tempdir");
    let path = td.path().to_str().unwrap().to_string();

    // open sled db
    melsec_mc::sled_cache::open_sled_db(&path).expect("open sled");

    // put entries and list
    melsec_mc::sled_cache::sled_put("D", "0xA8").expect("put D");
    melsec_mc::sled_cache::sled_put("X", "10").expect("put X");

    let entries = melsec_mc::sled_cache::sled_list().expect("list");
    // expect at least the two we just put
    let mut found_d = false;
    let mut found_x = false;
    for (k, _v) in entries.iter() {
        if k.eq_ignore_ascii_case("D") {
            found_d = true;
        }
        if k.eq_ignore_ascii_case("X") {
            found_x = true;
        }
    }
    assert!(found_d && found_x, "expected D and X keys in sled list");

    // remove X and check
    melsec_mc::sled_cache::sled_remove("X").expect("remove X");
    let entries2 = melsec_mc::sled_cache::sled_list().expect("list2");
    let mut found_x2 = false;
    for (k, _v) in entries2.iter() {
        if k.eq_ignore_ascii_case("X") {
            found_x2 = true;
        }
    }
    assert!(!found_x2, "X should be removed");

    // cleanup: remove tempdir (will be cleaned automatically)
    drop(td);
}
 
