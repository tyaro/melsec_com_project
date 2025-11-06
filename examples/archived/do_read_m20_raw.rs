use melsec_mc::*;
use melsec_mc::command_registry::create_read_bits_params;
use melsec_mc::endpoint::ConnectionTarget;
use serde_json::Value as JsonValue;

fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ") }

fn main() {
    let _ = melsec_mc::init_defaults();

    // build params and request body for M20 count=11
    let params = create_read_bits_params("M20", 11);
    let reg = melsec_mc::command_registry::GLOBAL_COMMAND_REGISTRY.get().expect("global registry not set");
    let spec = reg.get(melsec_mc::commands::Command::ReadBits).expect("spec");
    let request_data = spec.build_request(&params, Some(melsec_mc::plc_series::PLCSeries::R)).expect("build_request");

    // build MC payload
    let mc_payload = melsec_mc::request::McRequest::new()
        .with_access_route(melsec_mc::endpoint::ConnectionTarget::new().access_route.clone())
    .try_with_request_data(request_data.clone()).expect("build request")
        .build();

    println!("SENT (body) : {}", hex(&request_data));
    println!("SENT (frame): {}", hex(&mc_payload));

    // send and receive raw bytes
    let addr = ConnectionTarget::direct("192.168.1.40", 4020).addr;
    match melsec_mc::transport::send_and_recv_tcp(&addr, &mc_payload, Some(std::time::Duration::from_secs(5))) {
        Ok(buf) => {
            println!("RECV raw: {}", hex(&buf));
            let resp = melsec_mc::response::McResponse::try_new(&buf).expect("parse response");
            println!("has_end_code={}, end_code={:?}", resp.has_end_code, resp.end_code);
            println!("resp.data (hex): {}", hex(&resp.data));
            // attempt parse using spec
            match spec.parse_response(&params, &resp.data) {
                Ok(parsed) => println!("parsed: {}", parsed),
                Err(e) => println!("parse error: {}", e),
            }
        }
        Err(e) => println!("send error: {}", e),
    }
}
