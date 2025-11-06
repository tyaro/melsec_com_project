use melsec_mc::*;
use melsec_mc::command_registry::create_write_bits_params;
use melsec_mc::commands::Command;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ")
}

fn main() {
    // initialize embedded defaults (commands / error codes)
    let _ = init_defaults();

    // Build params for M20..M30 alternating true/false starting with true at M20
    let mut values: Vec<bool> = Vec::new();
    for i in 0..=10 { // M20..M30 inclusive -> 11 points
        values.push(i % 2 == 0); // even -> true, odd -> false
    }

    let params = create_write_bits_params("M20", &values);

    // get command spec
    let reg = melsec_mc::command_registry::GLOBAL_COMMAND_REGISTRY.get().expect("global registry not set");
    let spec = reg.get(Command::WriteBits).expect("spec not found");

    // build request data (MC payload body)
    let request_data = spec.build_request(&params, Some(melsec_mc::plc_series::PLCSeries::R)).expect("build_request");

    // build full MC request (no network send)
    let mc_payload = melsec_mc::request::McRequest::new()
        .with_access_route(melsec_mc::endpoint::ConnectionTarget::new().access_route.clone())
    .try_with_request_data(request_data.clone()).expect("build request")
        .build();

    println!("Request data (body) hex:\n{}", hex(&request_data));
    println!("MC payload (framed) hex:\n{}", hex(&mc_payload));
}
