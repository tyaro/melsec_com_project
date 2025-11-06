use melsec_mc::*;
use melsec_mc::mc_client::McClient;
use melsec_mc::endpoint::ConnectionTarget;
use melsec_mc::mc_define::Protocol;

fn main() {
    // build client targeting PLC
    let target = ConnectionTarget::direct("192.168.1.40", 4020);
    let client = McClient::new()
        .with_target(target)
        .with_protocol(Protocol::Tcp)
        .with_monitoring_timer(5u16);

    println!("Reading M20..M30 (11 points) ...");
    match client.read_bits("M20", 11) {
        Ok(v) => println!("read_bits response: {}", v),
        Err(e) => println!("read_bits failed: {}", e),
    }
}
