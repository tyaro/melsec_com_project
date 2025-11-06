use melsec_mc::*;
use melsec_mc::command_registry::create_write_bits_params;
use melsec_mc::endpoint::ConnectionTarget;
use melsec_mc::mc_define::Protocol;
use serde_json::Value as JsonValue;

fn pack_bits_lsb_first(values: &[bool]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut byte: u8 = 0;
    for (i, v) in values.iter().enumerate() {
        if *v { byte |= 1 << (i % 8); }
        if i % 8 == 7 {
            out.push(byte);
            byte = 0;
        }
    }
    if values.len() % 8 != 0 {
        out.push(byte);
    }
    out
}

fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ") }

fn main() {
    // initialize embedded defaults (commands and error codes)
    let _ = melsec_mc::init_defaults();
    // prepare values
    let mut values: Vec<bool> = Vec::new();
    for i in 0..=10 { values.push(i % 2 == 0); }

    let packed = pack_bits_lsb_first(&values);
    println!("Packed payload bytes (LSB-first): {}", hex(&packed));

    // create params via helper and override payload with packed bytes
    let mut params = create_write_bits_params("M20", &values);
    if let JsonValue::Object(ref mut map) = params {
        let payload_json: Vec<JsonValue> = packed.iter().map(|b| JsonValue::Number(serde_json::Number::from(*b))).collect();
        map.insert("payload".to_string(), JsonValue::Array(payload_json));
    }

    // build request via command spec
    let reg = melsec_mc::command_registry::GLOBAL_COMMAND_REGISTRY.get().expect("global registry not set");
    let spec = reg.get(melsec_mc::commands::Command::WriteBits).expect("spec not found");
    let request_data = spec.build_request(&params, Some(melsec_mc::plc_series::PLCSeries::R)).expect("build_request");

    println!("Request data (body) hex: {}", hex(&request_data));

    // send via TCP
    let mc_payload = melsec_mc::request::McRequest::new()
        .with_access_route(melsec_mc::endpoint::ConnectionTarget::new().access_route.clone())
    .try_with_request_data(request_data.clone()).expect("build request")
        .build();

    println!("MC payload (framed) hex: {}", hex(&mc_payload));

    match melsec_mc::transport::send_and_recv_tcp(&ConnectionTarget::direct("192.168.1.40", 4020).addr, &mc_payload, Some(std::time::Duration::from_secs(5))) {
        Ok(buf) => {
            println!("RECV raw: {}", hex(&buf));
            // parse MC response to inspect end code
            let resp = melsec_mc::response::McResponse::try_new(&buf).expect("parse response");
            println!("has_end_code={}, end_code={:?}", resp.has_end_code, resp.end_code);
            if resp.has_end_code {
                if let Some(code) = resp.end_code {
                    let name = melsec_mc::error_codes::code_name(code).unwrap_or_default();
                    let desc = melsec_mc::error_codes::code_description(code).unwrap_or_default();
                    println!("device end code: 0x{:04X} {} {}", code, name, desc);
                }
            }
        }
        Err(e) => {
            println!("send error: {}", e);
        }
    }
}
