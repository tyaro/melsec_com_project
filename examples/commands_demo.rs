use std::error::Error;

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ")
}

fn main() -> Result<(), Box<dyn Error>> {
    // Prefer loading `define/commands.toml` next to the executable. Fall back to bundled example.
    let reg = match melsec_mc::command_registry::CommandRegistry::from_exe_define() {
        Ok(r) => {
            println!("loaded commands from define/commands.toml next to executable");
            r
        }
        Err(_) => {
            let s = std::fs::read_to_string("examples/commands.example.toml")?;
            melsec_mc::command_registry::CommandRegistry::from_str(&s)?
        }
    };
    let spec = reg.get("read_blocks").expect("read_blocks spec");

    // Build params (same shape as unit test)
    let params = serde_json::json!({
        "word_blocks": [
            { "start_addr": 100u64, "device_code": 0xA8u64, "count": 2u64 },
            { "start_addr": 200u64, "device_code": 0xA8u64, "count": 4u64 }
        ],
        "bit_blocks": [
            { "start_addr": 300u64, "device_code": 0x9Cu64, "count": 5u64 }
        ]
    });

    let raw_req = spec.build_request(&params)?;
    println!("raw request bytes: {}", to_hex(&raw_req));

    // Build McRequest wrapper
    let mc_req = melsec_mc::request::McRequest::from_command_spec(spec, &params, None)?;
    println!("mc payload: {}", to_hex(&mc_req.build_payload()));

    // Craft a simulated response (words then bits)
    let mut resp: Vec<u8> = Vec::new();
    // word block 0: 2 words
    resp.extend_from_slice(&[0x22, 0x11, 0x44, 0x33]);
    // word block 1: 4 words
    resp.extend_from_slice(&[0x01,0x02, 0x03,0x04, 0x05,0x06, 0x07,0x08]);
    // bit block: 5 bits -> one byte, 0x0D
    resp.push(0x0D);

    println!("simulated response: {}", to_hex(&resp));
    let parsed = spec.parse_response(&params, &resp)?;
    println!("parsed response: {}", serde_json::to_string_pretty(&parsed)?);

    Ok(())
}
