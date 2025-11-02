use std::env;
use std::time::Duration;
use melsec_mc::MelsecClient;
use melsec_mc::parser::parse_mc3e_payload;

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
    let addr = env::args().nth(1).unwrap_or_else(|| "192.168.1.40:4020".to_string());
    let hex = env::args().nth(2).unwrap_or_else(|| "50 00 00 FF FF 03 00 0C 00 0A 00 01 04 00 00 00 00 00 A8 01 00".to_string());

    let payload = hex_to_bytes(&hex);
    let payload_hex = payload.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
    println!("[MC SEND RAW] payload hex: {}", payload_hex);

    match MelsecClient::connect_with_timeout(&addr, Duration::from_secs(5)).await {
        Ok(mut client) => {
            match client.send_raw(&payload).await {
                Ok(()) => println!("sent raw payload ok"),
                Err(e) => { eprintln!("send error: {:?}", e); return; }
            }

            // Try to read a frame (the existing recv_frame expects framed payloads, but
            // we still use it to collect bytes; it has heuristics for fragmented replies)
            match client.recv_frame().await {
                Ok(resp) => {
                    let resp_hex = resp.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
                    println!("[MC RECV] raw (len={}): {}", resp.len(), resp_hex);
                    // Try parsing the MC3E payload
                    match parse_mc3e_payload(&resp) {
                        Ok(p) => {
                            let ar_hex = p.access_route.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
                            println!("parse ok: subheader={:02X?}, access_route={}, request_data_len={}, data_len={}, has_end_code={}",
                                p.subheader, ar_hex, p.request_data_len, p.data.len(), p.has_end_code);
                            if p.has_end_code {
                                if p.data.len() >= 2 {
                                    let end_code = u16::from_le_bytes([p.data[0], p.data[1]]);
                                    println!("end code: 0x{:04X}", end_code);
                                    let data_bytes = &p.data[2..];
                                    let data_hex = data_bytes.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
                                    println!("payload data (after end code, len={}): {}", data_bytes.len(), data_hex);
                                } else {
                                    println!("payload contains end-code flag but data len < 2");
                                }
                            } else {
                                let data_hex = p.data.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
                                println!("payload data (len={}): {}", p.data.len(), data_hex);
                            }
                        }
                        Err(e) => println!("parse error: {:?}", e),
                    }
                }
                Err(e) => eprintln!("recv error: {:?}", e),
            }
        }
        Err(e) => eprintln!("connect error: {:?}", e),
    }
}
