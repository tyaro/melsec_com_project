use std::env;
use std::time::Duration;
use melsec_mc::{MelsecClient};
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
    println!("[USE STREAM] sending raw payload: {}", hex);

    match MelsecClient::connect_with_timeout(&addr, Duration::from_secs(10)).await {
        Ok(mut client) => {
            if let Err(e) = client.send_raw(&payload).await {
                eprintln!("send error: {:?}", e);
                return;
            }
            println!("sent payload, now creating StreamParser and waiting for frame...");
            let mut parser = client.into_stream_parser();
            match parser.next_frame().await {
                Ok(resp) => {
                    let resp_hex = resp.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
                    println!("[USE STREAM] received payload (len={}): {}", resp.len(), resp_hex);
                    match parse_mc3e_payload(&resp) {
                        Ok(p) => {
                            let subhex = p.subheader.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
                            let ar_hex = p.access_route.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ");
                            println!("parse ok: subheader={}, access_route={}, request_data_len={}, end_code={:?}, data_len={}",
                                subhex, ar_hex, p.request_data_len, p.end_code, p.data.len());
                        }
                        Err(e) => println!("parse error: {:?}", e),
                    }
                }
                Err(e) => eprintln!("parser error: {:?}", e),
            }
        }
        Err(e) => eprintln!("connect error: {:?}", e),
    }
}
