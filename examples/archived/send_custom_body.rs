use melsec_mc::*;
use melsec_mc::endpoint::ConnectionTarget;

fn hex_to_bytes(s: &str) -> Vec<u8> {
    s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
}

fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ") }

fn main() {
    // initialize registries (error codes helper)
    let _ = melsec_mc::init_defaults();

    // Body as specified by user (updated)
    let body_hex = "01 14 03 00 14 00 00 00 90 00 0B 00 10 10 10 10 10 10";
    let request_data = hex_to_bytes(body_hex);

    println!("Request data (body) hex: {}", hex(&request_data));

    // Build MC payload
    let mc_payload = melsec_mc::request::McRequest::new()
        .with_access_route(melsec_mc::endpoint::ConnectionTarget::new().access_route.clone())
    .try_with_request_data(request_data.clone()).expect("build request")
        .build();

    println!("MC payload (framed) hex: {}", hex(&mc_payload));

    // send via TCP
    let addr = ConnectionTarget::direct("192.168.1.40", 4020).addr;
    match melsec_mc::transport::send_and_recv_tcp(&addr, &mc_payload, Some(std::time::Duration::from_secs(5))) {
        Ok(buf) => {
            println!("SENT: {}", hex(&mc_payload));
            println!("RECV raw: {}", hex(&buf));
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
