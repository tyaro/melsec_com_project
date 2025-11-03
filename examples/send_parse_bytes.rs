use melsec_mc::parser::parse_mc_payload;
use melsec_mc::MelsecClient;
use std::env;
use std::time::Duration;

// Usage:
//   cargo run --example send_parse_bytes -- <host:port>
// Default: 192.168.1.40:4020

#[tokio::main]
async fn main() {
    // The byte sequence from the test (raw payload)
    let payload: Vec<u8> = vec![
        0x50, 0x00, 0x00, 0xFF, 0xFF, 0x03, 0x00, 0x0C, 0x00, 0x10, 0x00, 0x01, 0x04, 0x00, 0x00,
        0x64, 0x00, 0x00, 0x90, 0x02, 0x00,
    ];
    // Default target: PLC from your earlier notes. You can override with first arg "host:port".
    let addr = env::args()
        .nth(1)
        .unwrap_or_else(|| "192.168.1.40:4020".to_string());

    // If user passes "dry" as addr, run local parse-only demo instead of network I/O.
        if addr == "dry" {
        println!("Running dry-run local parse demo");
        let p = payload.clone();
            let r = parse_mc_payload(&p).unwrap();
        println!(
            "parsed: subheader={:02X?}, request_data_len={}, has_end_code={}",
            r.subheader, r.request_data_len, r.has_end_code
        );
        return;
    }

    let payload_hex = payload
        .iter()
        .map(|b| format!("{:02X}", b))
        .collect::<Vec<_>>()
        .join(" ");
    println!("[MC SEND RAW] payload: {}", payload_hex);

    // Connect with a modest timeout
    match MelsecClient::connect_with_timeout(&addr, Duration::from_secs(5)).await {
        Ok(mut client) => {
            match client.send_raw(&payload).await {
                Ok(()) => println!("sent payload ok"),
                Err(e) => {
                    eprintln!("send error: {:?}", e);
                    return;
                }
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
                        Ok(parsed) => {
                            let ar_hex = parsed
                                .access_route
                                .iter()
                                .map(|b| format!("{:02X}", b))
                                .collect::<Vec<_>>()
                                .join(" ");
                            println!("parse ok: subheader={:02X?}, access_route={}, request_data_len={}, data_len={}, has_end_code= {}",
                                parsed.subheader, ar_hex, parsed.request_data_len, parsed.data.len(), parsed.has_end_code);
                            if parsed.has_end_code && parsed.data.len() >= 2 {
                                let end_code = u16::from_le_bytes([parsed.data[0], parsed.data[1]]);
                                println!("end code: 0x{:04X}", end_code);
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
