use melsec_mc::parser::parse_mc_payload;
use melsec_mc::MelsecClient;
use std::env;
use std::time::Duration;

fn hex_to_bytes(s: &str) -> Vec<u8> {
    let mut v = Vec::new();
    let mut chars = s.chars().filter(|c| !c.is_whitespace());
    while let Some(hi) = chars.next() {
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
    let addr = env::args()
        .nth(1)
        .unwrap_or_else(|| "192.168.1.40:4020".to_string());
    // hex string provided by user (raw payload)
    let hex = env::args()
        .nth(2)
        .unwrap_or_else(|| "500000ffff03000c000a0001040000000000a80100".to_string());

    let payload = hex_to_bytes(&hex);
    println!("[MC SEND RAW] payload hex: {}", hex);

    match MelsecClient::connect_with_timeout(&addr, Duration::from_secs(5)).await {
        Ok(mut client) => {
            if let Err(e) = client.send_raw(&payload).await {
                eprintln!("send error: {:?}", e);
                return;
            }
            match client.recv_frame().await {
                Ok(resp) => {
                    let resp_hex = resp
                        .iter()
                        .map(|b| format!("{:02X}", b))
                        .collect::<Vec<_>>()
                        .join(" ");
                    println!("[MC RECV] raw (len={}): {}", resp.len(), resp_hex);
                    match parse_mc_payload(&resp) {
                        Ok(p) => {
                            let ar_hex = p
                                .access_route
                                .iter()
                                .map(|b| format!("{:02X}", b))
                                .collect::<Vec<_>>()
                                .join(" ");
                            println!("parse ok: subheader={:02X?}, access_route={}, request_data_len={}, data_len={}, has_end_code={}",
                                p.subheader, ar_hex, p.request_data_len, p.data.len(), p.has_end_code);
                            if let Some(ec) = p.end_code {
                                println!("end_code (explicit): 0x{:04X}", ec);
                            } else if p.has_end_code && p.data.len() >= 2 {
                                let end_code = u16::from_le_bytes([p.data[0], p.data[1]]);
                                println!("end_code (in-data): 0x{:04X}", end_code);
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
