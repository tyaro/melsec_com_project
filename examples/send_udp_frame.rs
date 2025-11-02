use std::env;
use std::time::Duration;
use tokio::time::timeout;
use tokio::net::UdpSocket;
// MelsecClient not required in this example
use melsec_mc::parser::parse_mc3e_payload;

// Usage:
//   cargo run --example send_udp_frame -- <host:port> "<hex bytes>"
// Example hex default is provided in the code; default host:port = 192.168.1.40:4021

fn hex_to_bytes(s: &str) -> Vec<u8> {
    let mut v = Vec::new();
    let mut chars = s.chars().filter(|c| !c.is_whitespace());
    loop {
        let hi = match chars.next() {
            Some(c) => c,
            None => break,
        };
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

#[tokio::main]
async fn main() {
    let addr = env::args().nth(1).unwrap_or_else(|| "192.168.1.40:4021".to_string());
    let hex = env::args().nth(2).unwrap_or_else(|| "50 00 00 FF FF 03 00 0C 00 0A 00 01 04 00 00 00 00 00 A8 01 00".to_string());

    // If user passes "dry" as first arg, parse the provided hex locally and exit.
    if addr == "dry" {
        println!("Running dry-run parse of hex: {}", hex);
        let payload = hex_to_bytes(&hex);
        match parse_mc3e_payload(&payload) {
            Ok(p) => println!("parsed: subheader={:02X?}, request_data_len={}, end_code={:?}, data_len={}", p.subheader, p.request_data_len, p.end_code, p.data.len()),
            Err(e) => println!("parse error: {:?}", e),
        }
        return;
    }
    let payload = hex_to_bytes(&hex);
    let payload_hex = payload.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
    println!("[MC SEND UDP RAW] payload hex: {}", payload_hex);

    // create UDP socket bound to ephemeral port
    let sock = UdpSocket::bind("0.0.0.0:0").await.expect("bind");
    match sock.send_to(&payload, &addr).await {
        Ok(n) => println!("sent {} bytes via UDP", n),
        Err(e) => { eprintln!("udp send error: {:?}", e); return; }
    }

    // wait up to 2s for response
    let mut buf = vec![0u8; 8192];
    match timeout(Duration::from_secs(2), sock.recv_from(&mut buf)).await {
        Ok(Ok((n, src))) => {
            buf.truncate(n);
            let hex = buf.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
            println!("[MC RECV UDP] from {}: {} (len={})", src, hex, n);
            // If response contains 2-byte length prefix, strip it
            if n >= 2 {
                let maybe_len = u16::from_le_bytes([buf[0], buf[1]]) as usize;
                if maybe_len + 2 == n {
                    let payload = buf[2..].to_vec();
                    let payload_hex = payload.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
                    println!("[MC RECV UDP] payload (len={}): {}", payload.len(), payload_hex);
                    match parse_mc3e_payload(&payload) {
                        Ok(p) => {
                            let ar_hex = p.access_route.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
                            println!("parse ok: subheader={:02X?}, access_route={}, request_data_len={}, end_code={:?}, data_len={}", p.subheader, ar_hex, p.request_data_len, p.end_code, p.data.len());
                        }
                        Err(e) => println!("parse error: {:?}", e),
                    }
                    return;
                }
            }
            // otherwise attempt parse on raw buffer
            match parse_mc3e_payload(&buf) {
                Ok(p) => {
                    let ar_hex = p.access_route.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
                    println!("parse ok: subheader={:02X?}, access_route={}, request_data_len={}, end_code={:?}, data_len={}", p.subheader, ar_hex, p.request_data_len, p.end_code, p.data.len());
                }
                Err(e) => println!("parse error: {:?}", e),
            }
        }
        Ok(Err(e)) => eprintln!("udp recv error: {:?}", e),
        Err(_) => println!("udp recv timed out (2s)")
    }
}
