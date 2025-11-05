use melsec_mc::command_registry::create_write_bits_params;
use melsec_mc::command_registry::CommandRegistry;
use melsec_mc::commands::Command;

#[test]
fn diag_build_write_bits_params() {
    // Build params for write_bits targeting M0 with 3 bits
    let params = create_write_bits_params("M0", &[true, false, true]);
    // Load command spec from embedded commands.toml
    let reg = CommandRegistry::from_str(include_str!("../src/commands.toml")).expect("load commands");
    let spec = reg.get(Command::WriteBits).expect("spec");
    let req = spec.build_request(&params, None).expect("build_request");

    // Print hex
    let hex = req.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
    println!("REQUEST BYTES: {}", hex);

    // According to request_format: command(2) subcommand(2) start_addr(3) device_code(1) count(2) payload...
    if req.len() >= 10 {
        let device_code = req[7];
        let count = u16::from_le_bytes([req[8], req[9]]);
        let payload = &req[10..];
        println!("device_code=0x{:02X}, count={}, payload_len={}", device_code, count, payload.len());
    } else {
        println!("request too short to decode header");
    }
}
