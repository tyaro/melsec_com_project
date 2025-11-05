use melsec_mc::*;
use melsec_mc::mc_client::McClient;
use melsec_mc::endpoint::ConnectionTarget;
use melsec_mc::mc_define::Protocol;

fn main() {
    // Build client targeted at provided PLC
    let target = ConnectionTarget::direct("192.168.1.40", 4020);
    let client = McClient::new()
        .with_target(target)
        .with_protocol(Protocol::Tcp)
        .with_monitoring_timer(5u16);

    // Build alternating True/False for M20..M30 (11 points), starting True at M20
    let mut values: Vec<bool> = Vec::new();
    for i in 0..=10 { values.push(i % 2 == 0); }

    println!("About to write M20..M30 (11 points) with alternating True/False starting True at M20.");
    // Show planned bits
    println!("Values: {:?}", values);

    match client.write_bits("M20", &values) {
        Ok(v) => {
            println!("write_bits succeeded. Parsed response: {}", v);
        }
        Err(e) => {
            println!("write_bits failed: {}", e);
        }
    }
}
