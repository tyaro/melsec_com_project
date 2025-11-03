use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();

    // Connect to the real PLC. Port 4020 is open according to your Test-NetConnection.
    let addr = "192.168.1.40:4020";
    println!("connecting to {} (timeout=5s)", addr);

    let mut client =
        match melsec_mc::MelsecClient::connect_with_timeout(addr, Duration::from_secs(5)).await {
            Ok(c) => c,
            Err(e) => {
                eprintln!("connect error: {}", e);
                return Ok(());
            }
        };

    // Attach a ConnectionTarget so we can use the convenience `read_*_for` APIs which
    // build requests using the stored target (access route / monitor timer).
    let target = melsec_mc::ConnectionTarget::direct(addr.to_string());
    client.set_target(target);

    // --- Quick re-check: read D10 only over TCP to confirm value observed via UDP ---
    println!("\nTCP re-read: D10 (1 word) via read_words_for");
    match client.read_words_for("D", 10, 1).await {
        Ok(words) => {
            if let Some(w) = words.first() {
                println!("TCP D10 = {} (0x{:04X})", w, w);
            } else {
                println!("TCP D10: no data returned");
            }
        }
        Err(e) => println!("TCP read_words_for error: {}", e),
    }

    // Read D0 .. D1 (2 words) to make response slightly larger for capture
    let start = 0u32;
    let count = 100u16;
    println!(
        "reading D{}..D{} ({} words)",
        start,
        start + count as u32 - 1,
        count
    );

    match client.read_words_for("D", start, count).await {
        Ok(words) => {
            for (i, w) in words.iter().enumerate() {
                println!("D{} = {} (0x{:04X})", start + i as u32, w, w);
            }
        }
        Err(e) => eprintln!("read_words error: {}", e),
    }

    // Try a UDP probe to port 4021 (some PLCs/responders use UDP or have UDP enabled)
    println!("\nUDP probe to 192.168.1.40:4021");
    let udp_socket = tokio::net::UdpSocket::bind("0.0.0.0:0").await?;
    // Build full MC3E request frame (subheader + access route + req_data_len + monitor_timer + request_data)
    // request_data = command(2) + subcommand(2) + addr(3) + device_code(1) + count(2)
    let mut request_data: Vec<u8> = Vec::new();
    // command 0x0401 (low byte first)
    request_data.extend_from_slice(&[0x01, 0x04]);
    // subcommand
    request_data.extend_from_slice(&[0x00, 0x00]);
    // start address (3 bytes little-endian)
    request_data.push((start & 0xFF) as u8);
    request_data.push(((start >> 8) & 0xFF) as u8);
    request_data.push(((start >> 16) & 0xFF) as u8);
    // device code
    request_data.push(0xA8);
    // number of points (words) little-endian
    request_data.extend_from_slice(&count.to_le_bytes());

    // monitor timer (2 bytes) - set to 0 for now
    let monitor_timer = 0u16;

    // request_data_len: monitor_timer(2) + request_data.len()
    let req_len = (2usize + request_data.len()) as u16;

    // access route: 5 bytes (use zeros for direct connection)
    let access_route: [u8; 5] = [0x00, 0xFF, 0xFF, 0x03, 0x00];

    // assemble payload
    let mut full_payload: Vec<u8> = Vec::new();
    // subheader for request
    full_payload.extend_from_slice(&[0x50, 0x00]);
    // access route
    full_payload.extend_from_slice(&access_route);
    // request data length (2 bytes little-endian)
    full_payload.extend_from_slice(&req_len.to_le_bytes());
    // monitor timer
    full_payload.extend_from_slice(&monitor_timer.to_le_bytes());
    // request data
    full_payload.extend_from_slice(&request_data);

    // send raw MC3E request (some devices expect subheader+body only)
    println!(
        "[MC SEND UDP] payload: {}",
        full_payload
            .iter()
            .map(|b| format!("{:02X}", b))
            .collect::<Vec<_>>()
            .join(" ")
    );
    let _ = udp_socket.send_to(&full_payload, "192.168.1.40:4021").await;
    // wait up to 2s for a UDP response
    match tokio::time::timeout(std::time::Duration::from_secs(2), async {
        let mut buf = vec![0u8; 4096];
        let (n, src) = udp_socket.recv_from(&mut buf).await?;
        buf.truncate(n);
        Ok::<(Vec<u8>, std::net::SocketAddr), Box<dyn std::error::Error>>((buf, src))
    })
    .await
    {
        Ok(Ok((buf, src))) => {
            println!(
                "[MC RECV UDP] from {}: {}",
                src,
                buf.iter()
                    .map(|b| format!("{:02X}", b))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            // try parsing with library helper to decode words
            match melsec_mc::parser::parse_mc_payload(&buf) {
                Ok(frame) => {
                    println!("parsed: subheader={:02X?}, access_route={:02X?}, request_data_len={}, has_end_code={}", frame.subheader, frame.access_route, frame.request_data_len, frame.has_end_code);
                    if frame.has_end_code {
                        println!("end_code={:04X}", frame.end_code.unwrap_or(0));
                    }
                    let words = frame.data_as_words();
                    println!("decoded {} words:", words.len());
                    for (i, w) in words.iter().enumerate() {
                        println!("D{} = {} (0x{:04X})", start + i as u32, w, w);
                    }
                }
                Err(e) => println!("parser error: {}", e),
            }
        }
        _ => println!("no UDP response within 2s"),
    }

    // Also try UDP send (just subheader+body)
    // Also send raw version of full_payload over UDP
    println!(
        "[MC SEND UDP raw] payload: {}",
        full_payload
            .iter()
            .map(|b| format!("{:02X}", b))
            .collect::<Vec<_>>()
            .join(" ")
    );
    let _ = udp_socket.send_to(&full_payload, "192.168.1.40:4021").await;
    match tokio::time::timeout(std::time::Duration::from_secs(2), async {
        let mut buf = vec![0u8; 4096];
        let (n, src) = udp_socket.recv_from(&mut buf).await?;
        buf.truncate(n);
        Ok::<(Vec<u8>, std::net::SocketAddr), Box<dyn std::error::Error>>((buf, src))
    })
    .await
    {
        Ok(Ok((buf, src))) => {
            println!(
                "[MC RECV UDP raw] from {}: {}",
                src,
                buf.iter()
                    .map(|b| format!("{:02X}", b))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
        _ => println!("no UDP raw response within 2s"),
    }

    // Try sending the raw MC payload over the existing TCP connection.
    // Some modules expect just the MC subheader+body on the TCP stream.
    println!(
        "\n[MC SEND TCP raw] payload: {}",
        full_payload
            .iter()
            .map(|b| format!("{:02X}", b))
            .collect::<Vec<_>>()
            .join(" ")
    );
    if let Err(e) = client.send_raw(&full_payload).await {
        println!("send_raw error: {}", e);
    } else {
        match tokio::time::timeout(std::time::Duration::from_secs(2), client.recv_raw()).await {
            Ok(Ok(buf)) => println!(
                "[MC RECV TCP raw] {}",
                buf.iter()
                    .map(|b| format!("{:02X}", b))
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            Ok(Err(e)) => println!("recv_raw error: {}", e),
            Err(_) => println!("no TCP raw response within 2s"),
        }
    }

    // --- Write test: write one word to D1000 and read back ---
    println!("\nAttempting write to D1000 (1 word)");
    // build write request (subheader+access_route+req_len+monitor_timer+request_data)
    let write_addr = 1000u32;
    let write_count = 1u16;
    let write_value: u16 = 0x55AA; // test pattern

    // Build request_data: command (0x0114), subcommand (0x0000), start_address(3 bytes LE), device code, count (LE), write data (words LE)
    let mut write_req_data: Vec<u8> = Vec::new();
    // command 0x0114 -> bytes big-endian as used by builder (01 14)
    write_req_data.extend_from_slice(&0x0114u16.to_be_bytes());
    // subcommand (Q-series word) 0x0000
    write_req_data.extend_from_slice(&0x0000u16.to_be_bytes());
    // start address (3 bytes little-endian)
    write_req_data.push((write_addr & 0xFF) as u8);
    write_req_data.push(((write_addr >> 8) & 0xFF) as u8);
    write_req_data.push(((write_addr >> 16) & 0xFF) as u8);
    // device code for D
    let dev_code = match melsec_mc::MelsecClient::device_name_to_code("D") {
        Ok(b) => b,
        Err(e) => {
            println!("device code lookup error: {}", e);
            0xA8
        }
    };
    write_req_data.push(dev_code);
    // count (little-endian)
    write_req_data.extend_from_slice(&write_count.to_le_bytes());
    // write data: each word little-endian
    write_req_data.extend_from_slice(&write_value.to_le_bytes());

    let monitor_timer = 0u16;
    let req_len = (2usize + write_req_data.len()) as u16; // monitor_timer + request_data

    let mut write_payload: Vec<u8> = Vec::new();
    write_payload.extend_from_slice(&[0x50, 0x00]);
    write_payload.extend_from_slice(&access_route);
    write_payload.extend_from_slice(&req_len.to_le_bytes());
    write_payload.extend_from_slice(&monitor_timer.to_le_bytes());
    write_payload.extend_from_slice(&write_req_data);

    println!(
        "[MC SEND TCP WRITE] payload: {}",
        write_payload
            .iter()
            .map(|b| format!("{:02X}", b))
            .collect::<Vec<_>>()
            .join(" ")
    );
    if let Err(e) = client.send_raw(&write_payload).await {
        println!("write send_raw error: {}", e);
    } else {
        // read reply
        match tokio::time::timeout(std::time::Duration::from_secs(2), client.recv_raw()).await {
            Ok(Ok(buf)) => {
                let hex = buf
                    .iter()
                    .map(|b| format!("{:02X}", b))
                    .collect::<Vec<_>>()
                    .join(" ");
                println!("[MC RECV TCP WRITE raw] {}", hex);
                match melsec_mc::parser::parse_mc_payload(&buf) {
                    Ok(frame) => {
                        if let Some(ec) = frame.end_code {
                            println!("write end_code=0x{:04X}", ec);
                        } else if frame.has_end_code && frame.data.len() >= 2 {
                            let ec = u16::from_le_bytes([frame.data[0], frame.data[1]]);
                            println!("write end_code(in-data)=0x{:04X}", ec);
                        }
                    }
                    Err(e) => println!("write parse error: {}", e),
                }
            }
            Ok(Err(e)) => println!("recv_raw error after write: {}", e),
            Err(_) => println!("no write reply within timeout"),
        }
    }

    // read back D1000 via convenience API
    println!("\nRead back D1000 via read_words_for");
    match client.read_words_for("D", write_addr, write_count).await {
        Ok(words) => {
            for (i, w) in words.iter().enumerate() {
                println!("D{} = {} (0x{:04X})", write_addr + i as u32, w, w);
            }
        }
        Err(e) => println!("read back error: {}", e),
    }

    // --- Same write using the new high-level API (write_words_for) ---
    println!("\nNow using client.write_words_for for single-word write to D1000");
    match client
        .write_words_for("D", write_addr, &[write_value])
        .await
    {
        Ok(()) => println!("client.write_words_for succeeded for D{}", write_addr),
        Err(e) => println!("client.write_words_for error: {}", e),
    }

    // --- Multi-word write test: write 4 words starting at D1000 and read back ---
    println!("\nAttempting multi-word write to D1000..D1003 (4 words)");
    let mw_addr = 1000u32;
    let mw_count = 4u16;
    let mw_values: [u16; 4] = [0x1111, 0x2222, 0x3333, 0x4444];

    let mut mw_req_data: Vec<u8> = Vec::new();
    // command 0x0114 (write words) BE
    mw_req_data.extend_from_slice(&0x0114u16.to_be_bytes());
    // subcommand (word)
    mw_req_data.extend_from_slice(&0x0000u16.to_be_bytes());
    // start address (3 bytes LE)
    mw_req_data.push((mw_addr & 0xFF) as u8);
    mw_req_data.push(((mw_addr >> 8) & 0xFF) as u8);
    mw_req_data.push(((mw_addr >> 16) & 0xFF) as u8);
    // device code for D
    mw_req_data.push(dev_code);
    // count (LE)
    mw_req_data.extend_from_slice(&mw_count.to_le_bytes());
    // data words (each LE)
    for v in mw_values.iter() {
        mw_req_data.extend_from_slice(&v.to_le_bytes());
    }

    let mw_req_len = (2usize + mw_req_data.len()) as u16;
    let mut mw_payload: Vec<u8> = Vec::new();
    mw_payload.extend_from_slice(&[0x50, 0x00]);
    mw_payload.extend_from_slice(&access_route);
    mw_payload.extend_from_slice(&mw_req_len.to_le_bytes());
    mw_payload.extend_from_slice(&monitor_timer.to_le_bytes());
    mw_payload.extend_from_slice(&mw_req_data);

    println!(
        "[MC SEND TCP WRITE MULTI] payload: {}",
        mw_payload
            .iter()
            .map(|b| format!("{:02X}", b))
            .collect::<Vec<_>>()
            .join(" ")
    );
    if let Err(e) = client.send_raw(&mw_payload).await {
        println!("multi write send_raw error: {}", e);
    } else {
        match tokio::time::timeout(std::time::Duration::from_secs(2), client.recv_raw()).await {
            Ok(Ok(buf)) => {
                println!(
                    "[MC RECV TCP WRITE MULTI raw] {}",
                    buf.iter()
                        .map(|b| format!("{:02X}", b))
                        .collect::<Vec<_>>()
                        .join(" ")
                );
                match melsec_mc::parser::parse_mc_payload(&buf) {
                    Ok(frame) => {
                        if let Some(ec) = frame.end_code {
                            println!("multi write end_code=0x{:04X}", ec);
                        }
                    }
                    Err(e) => println!("multi write parse error: {}", e),
                }
            }
            Ok(Err(e)) => println!("recv_raw error after multi write: {}", e),
            Err(_) => println!("no multi-write reply within timeout"),
        }
    }

    // read back the 4 words
    println!("\nRead back D1000..D1003 via read_words_for");
    match client.read_words_for("D", mw_addr, mw_count).await {
        Ok(words) => {
            for (i, w) in words.iter().enumerate() {
                println!("D{} = {} (0x{:04X})", mw_addr + i as u32, w, w);
            }
        }
        Err(e) => println!("read back multi error: {}", e),
    }

    // --- Multi-word write using the new API ---
    println!("\nNow using client.write_words_for for multi-word write to D1000..D1003");
    match client.write_words_for("D", mw_addr, &mw_values).await {
        Ok(()) => println!(
            "client.write_words_for succeeded for D{}..D{}",
            mw_addr,
            mw_addr + mw_count as u32 - 1
        ),
        Err(e) => println!("client.write_words_for error: {}", e),
    }

    // Read back again to confirm
    println!("\nRead back D1000..D1003 after write_words_for");
    match client.read_words_for("D", mw_addr, mw_count).await {
        Ok(words) => {
            for (i, w) in words.iter().enumerate() {
                println!("D{} = {} (0x{:04X})", mw_addr + i as u32, w, w);
            }
        }
        Err(e) => println!("read back multi error: {}", e),
    }

    Ok(())
}
