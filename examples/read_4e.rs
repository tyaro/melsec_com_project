use std::env;
use std::time::Duration;
use tokio::time::timeout;

// このサンプルは MC3E/MC4E 形式の読み取り要求を PLC に送信し、受信結果を解析して表示します。
// TCP（ポート 4020）と UDP（ポート 4021）に対応しています。オプション引数:
//   <proto> <host> [start] [count] [serial] [len]
// `serial` (u16) を指定し非ゼロなら、そのシリアルを含む MC4E ヘッダ（0x54）で送信します。

fn device_code_for(name: &str) -> u8 {
    match name {
        "D" => 0xA8,
        "M" => 0x90,
        _ => 0xA8,
    }
}

/// Build read-words payload. If `serial` is Some, build MC4E-style header (0x54 + serial + 00 00).
/// Otherwise build MC3E (0x50) style header. Returned Vec is payload.
fn build_read_words_payload(
    access_route: [u8; 5],
    start: u32,
    count: u16,
    serial: Option<u16>,
    force_mc4e: bool,
) -> Vec<u8> {
    use melsec_mc::mc4e::{
        MC4E_SUBHEADER_REQUEST, MC_CMD_READ_WORD, MC_SUBCMD_Q_WORD, MC_SUBHEADER_REQUEST,
    };
    let mut request_data: Vec<u8> = Vec::new();
    request_data.extend_from_slice(&MC_CMD_READ_WORD.to_be_bytes());
    request_data.extend_from_slice(&MC_SUBCMD_Q_WORD.to_be_bytes());
    request_data.push((start & 0xFF) as u8);
    request_data.push(((start >> 8) & 0xFF) as u8);
    request_data.push(((start >> 16) & 0xFF) as u8);
    request_data.push(device_code_for("D"));
    request_data.extend_from_slice(&count.to_le_bytes());

    let monitor_timer = 0u16;
    let req_len = (2usize + request_data.len()) as u16; // monitor_timer + request_data

    let use_mc4e = force_mc4e || serial.is_some();
    let mut payload: Vec<u8> = Vec::new();
    if use_mc4e {
        payload.extend_from_slice(&MC4E_SUBHEADER_REQUEST);
        let s = serial.unwrap_or(0u16);
        payload.extend_from_slice(&s.to_le_bytes());
        payload.extend_from_slice(&[0x00u8, 0x00u8]);
        payload.extend_from_slice(&access_route);
        payload.extend_from_slice(&req_len.to_le_bytes());
        payload.extend_from_slice(&monitor_timer.to_le_bytes());
        payload.extend_from_slice(&request_data);
    } else {
        payload.extend_from_slice(&MC_SUBHEADER_REQUEST);
        payload.extend_from_slice(&access_route);
        payload.extend_from_slice(&req_len.to_le_bytes());
        payload.extend_from_slice(&monitor_timer.to_le_bytes());
        payload.extend_from_slice(&request_data);
    }
    payload
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        println!(
            "使い方: cargo run --example read_4e -- <tcp|udp> <host> [start] [count] [serial]"
        );
        println!("例: cargo run --example read_4e -- tcp 192.168.1.140 10 1 1");
        return Ok(());
    }
    let proto = args[1].as_str();
    let host = args[2].as_str();
    let start: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(10);
    let count: u16 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(1);
    let serial: Option<u16> = args.get(5).and_then(|s| s.parse().ok()).filter(|&v| v != 0);

    // access route: direct
    let access_route = [0x00, 0xFF, 0xFF, 0x03, 0x00];
    let payload = build_read_words_payload(access_route, start, count, serial, false);
    let payload_hex = payload
        .iter()
        .map(|b| format!("{:02X}", b))
        .collect::<Vec<_>>()
        .join(" ");
    println!("ペイロード: {}", payload_hex);

    // Optional mode: seq:N or parallel:N passed as 7th arg (args[6])
    if let Some(mode_arg) = args.get(6) {
        if let Some(stripped) = mode_arg.strip_prefix("seq:") {
            let n: usize = stripped.parse().unwrap_or(1);
            println!("Running sequential {} reads (MC4E, auto-serial)", n);
            for i in 0..n {
                let saddr = start + (i as u32) * (count as u32);
                let pl = build_read_words_payload(access_route, saddr, count, serial, true);
                let to_send = pl.clone();
                if proto == "udp" {
                    let addr = format!("{}:4021", host);
                    let sock = tokio::net::UdpSocket::bind("0.0.0.0:0").await?;
                    let _ = sock.send_to(&pl, &addr).await?;
                    match timeout(Duration::from_secs(3), async {
                        let mut buf = vec![0u8; 8192];
                        let (n, src) = sock.recv_from(&mut buf).await?;
                        buf.truncate(n);
                        Ok::<(Vec<u8>, _), std::io::Error>((buf, src))
                    })
                    .await
                    {
                        Ok(Ok((buf, src))) => println!(
                            "seq[{}] recv {} bytes from {}: {}",
                            i,
                            buf.len(),
                            src,
                            buf.iter()
                                .map(|b| format!("{:02X}", b))
                                .collect::<Vec<_>>()
                                .join(" ")
                        ),
                        _ => println!("seq[{}] no UDP response within timeout", i),
                    }
                } else {
                    let addr = format!("{}:4020", host);
                    let mut client = match melsec_mc::MelsecClient::connect_with_timeout(
                        &addr,
                        Duration::from_secs(5),
                    )
                    .await
                    {
                        Ok(c) => c,
                        Err(e) => {
                            println!("seq[{}] connect error: {}", i, e);
                            continue;
                        }
                    };
                    if let Err(e) = client.send_raw(&to_send).await {
                        println!("seq[{}] send error: {}", i, e);
                        continue;
                    }
                    match timeout(Duration::from_secs(3), client.recv_raw()).await {
                        Ok(Ok(buf)) => println!(
                            "seq[{}] recv {} bytes: {}",
                            i,
                            buf.len(),
                            buf.iter()
                                .map(|b| format!("{:02X}", b))
                                .collect::<Vec<_>>()
                                .join(" ")
                        ),
                        _ => println!("seq[{}] no TCP response within timeout", i),
                    }
                }
            }
            return Ok(());
        }
        if let Some(stripped) = mode_arg.strip_prefix("parallel:") {
            let n: usize = stripped.parse().unwrap_or(1);
            println!("Running parallel {} reads (MC4E, auto-serial)", n);
            let mut handles = Vec::new();
            for i in 0..n {
                let host = host.to_string();

                let proto = proto.to_string();
                let saddr = start + (i as u32) * (count as u32);
                handles.push(tokio::spawn(async move {
                    let pl = build_read_words_payload(access_route, saddr, count, serial, true);
                    if proto == "udp" {
                        let addr = format!("{}:4021", host);
                        match tokio::net::UdpSocket::bind("0.0.0.0:0").await {
                            Ok(sock) => {
                                let _ = sock.send_to(&pl, &addr).await;
                                match timeout(Duration::from_secs(3), async {
                                    let mut buf = vec![0u8; 8192];
                                    let (n, src) = sock.recv_from(&mut buf).await?;
                                    buf.truncate(n);
                                    Ok::<(Vec<u8>, _), std::io::Error>((buf, src))
                                })
                                .await
                                {
                                    Ok(Ok((buf, src))) => println!(
                                        "par recv from {}: {}",
                                        src,
                                        buf.iter()
                                            .map(|b| format!("{:02X}", b))
                                            .collect::<Vec<_>>()
                                            .join(" ")
                                    ),
                                    _ => println!("par no UDP response (addr={})", addr),
                                }
                            }
                            Err(e) => println!("par udp bind error: {}", e),
                        }
                    } else {
                        let addr = format!("{}:4020", host);
                        match melsec_mc::MelsecClient::connect_with_timeout(
                            &addr,
                            Duration::from_secs(5),
                        )
                        .await
                        {
                            Ok(mut client) => {
                                if let Err(e) = client.send_raw(&pl).await {
                                    println!("par send error: {}", e);
                                    return;
                                }
                                match timeout(Duration::from_secs(3), client.recv_raw()).await {
                                    Ok(Ok(buf)) => println!(
                                        "par recv {} bytes: {}",
                                        buf.len(),
                                        buf.iter()
                                            .map(|b| format!("{:02X}", b))
                                            .collect::<Vec<_>>()
                                            .join(" ")
                                    ),
                                    _ => println!("par no TCP response (addr={})", addr),
                                }
                            }
                            Err(e) => println!("par connect error: {}", e),
                        }
                    }
                }));
            }
            for h in handles {
                let _ = h.await;
            }
            return Ok(());
        }
    }

    match proto {
        "udp" => {
            let port = 4021u16;
            let addr = format!("{}:{}", host, port);
            let sock = tokio::net::UdpSocket::bind("0.0.0.0:0").await?;
            println!("sending UDP to {}", addr);
            let _ = sock.send_to(&payload, &addr).await?;
            match timeout(Duration::from_secs(3), async {
                let mut buf = vec![0u8; 8192];
                let (n, src) = sock.recv_from(&mut buf).await?;
                buf.truncate(n);
                Ok::<(Vec<u8>, std::net::SocketAddr), std::io::Error>((buf, src))
            })
            .await
            {
                Ok(Ok((buf, src))) => {
                    println!(
                        "recv {} bytes from {}: {}",
                        buf.len(),
                        src,
                        buf.iter()
                            .map(|b| format!("{:02X}", b))
                            .collect::<Vec<_>>()
                            .join(" ")
                    );
                    match melsec_mc::parser::parse_mc_payload(&buf) {
                        Ok(frame) => {
                            println!(
                                "parsed: subheader={:02X?}, end_code={:?}, data_len={}",
                                frame.subheader,
                                frame.end_code,
                                frame.data.len()
                            );
                            if frame.has_end_code {
                                println!("end_code(in-data) present");
                            }
                            let words = frame.data_as_words();
                            for (i, w) in words.iter().enumerate() {
                                println!("D{} = {} (0x{:04X})", start + i as u32, w, w);
                            }
                        }
                        Err(e) => println!("parse error: {:?}", e),
                    }
                }
                _ => println!("no UDP response within timeout"),
            }
        }
        "tcp" => {
            let port = 4020u16;
            let addr = format!("{}:{}", host, port);
            println!("connecting to {} (timeout 5s)", addr);
            let mut client =
                match melsec_mc::MelsecClient::connect_with_timeout(&addr, Duration::from_secs(5))
                    .await
                {
                    Ok(c) => c,
                    Err(e) => {
                        eprintln!("connect error: {}", e);
                        return Ok(());
                    }
                };
            // send payload
            if let Err(e) = client.send_raw(&payload).await {
                eprintln!("send_raw error: {}", e);
                return Ok(());
            }
            match timeout(Duration::from_secs(3), client.recv_raw()).await {
                Ok(Ok(buf)) => {
                    println!(
                        "recv {} bytes: {}",
                        buf.len(),
                        buf.iter()
                            .map(|b| format!("{:02X}", b))
                            .collect::<Vec<_>>()
                            .join(" ")
                    );
                    match melsec_mc::parser::parse_mc_payload(&buf) {
                        Ok(frame) => {
                            println!(
                                "parsed: subheader={:02X?}, end_code={:?}, data_len={}",
                                frame.subheader,
                                frame.end_code,
                                frame.data.len()
                            );
                            let words = frame.data_as_words();
                            for (i, w) in words.iter().enumerate() {
                                println!("D{} = {} (0x{:04X})", start + i as u32, w, w);
                            }
                        }
                        Err(e) => println!("parse error: {:?}", e),
                    }
                }
                Ok(Err(e)) => println!("recv_raw error: {}", e),
                Err(_) => println!("no TCP response within timeout"),
            }
        }
        _ => println!("unknown proto; use tcp or udp"),
    }

    Ok(())
}
