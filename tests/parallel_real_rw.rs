use std::env;
use std::time::Duration;

use melsec_mc::{init_defaults};
use melsec_mc::mc_client::McClient;
use melsec_mc::mc_define::Protocol;
use melsec_mc::endpoint::ConnectionTarget;
use melsec_mc::request::McRequest;
use melsec_mc::command_registry::{GLOBAL_COMMAND_REGISTRY, create_read_bits_params, create_read_words_params};
use melsec_mc::device::parse_device_and_address;
use melsec_mc::commands::Command;

fn should_run() -> bool { env::var("RUN_REAL_TESTS").map(|v| v == "1").unwrap_or(false) }
fn allow_write() -> bool { env::var("RUN_REAL_WRITE").map(|v| v == "1").unwrap_or(false) }

fn build_client_for(addr: &str, tcp_port: u16, network_number: u8) -> McClient {
    init_defaults().expect("init defaults");
    let access_route = melsec_mc::mc_define::AccessRoute::default()
        .with_network_number(network_number)
        .with_pc_number(0xffu8)
        .with_io_number(0x03ff)
        .with_station_number(0x00u8);

    let target = ConnectionTarget::new()
        .with_ip(addr)
        .with_port(tcp_port)
        .with_access_route(access_route)
        .build();

    McClient::new()
        .with_target(target)
        .with_protocol(Protocol::Tcp)
        .with_monitoring_timer(5)
}

#[tokio::test]
async fn parallel_real_read_write_sample() {
    if !should_run() { eprintln!("skipping parallel_real_read_write_sample (set RUN_REAL_TESTS=1 to enable)"); return; }
    if !allow_write() { eprintln!("skipping write operations (set RUN_REAL_WRITE=1 to enable)"); return; }

    // device1 defaults (can be overridden via env)
    let dev1_ip = env::var("PLC1_ADDR").unwrap_or_else(|_| env::var("PLC_ADDR").unwrap_or_else(|_| "192.168.1.40".to_string()));
    let dev1_port = env::var("PLC1_TCP_PORT").ok().and_then(|s| s.parse::<u16>().ok()).unwrap_or(4020u16);
    // device2 defaults
    let dev2_ip = env::var("PLC2_ADDR").unwrap_or_else(|_| env::var("PLC_ADDR").unwrap_or_else(|_| "192.168.1.42".to_string()));
    let dev2_port = env::var("PLC2_TCP_PORT").ok().and_then(|s| s.parse::<u16>().ok()).unwrap_or(4300u16);

    // We'll perform conservative sample writes inside the allowed ranges.
    // Device1: M1000.., D1000..
    // Device2: M1100.., D1100..
    let handle1 = tokio::spawn(async move {
    let client = build_client_for(&dev1_ip, dev1_port, 0u8).with_client_name("parallel_dev1");

        // M1000: write 20 nibbles (sample)
        let m_device = "M1000";
        let nibble_values: Vec<u8> = (0..20).map(|i| if i % 2 == 0 { 0x1u8 } else { 0x0u8 }).collect();

        // preserve original
        let (dev, addr) = parse_device_and_address(m_device).expect("parse device");
        let read_params = create_read_bits_params(m_device, 20);
        let reg = GLOBAL_COMMAND_REGISTRY.get().expect("global registry");
        let read_spec = reg.get(Command::ReadBits).expect("read_bits spec");
        let read_data = read_spec.build_request(&read_params, Some(client.plc_series)).expect("build read request");
        let read_payload = McRequest::new().with_access_route(client.target.access_route.clone()).with_request_data(read_data).build();
        let timeout = if client.monitoring_timer > 0 { Some(Duration::from_secs(client.monitoring_timer as u64)) } else { None };
        let read_raw = melsec_mc::transport::send_and_recv_tcp(&client.target.addr, &read_payload, timeout).await.expect("initial read send/recv");
        let resp = melsec_mc::response::McResponse::new(&read_raw);
        assert!(!resp.has_end_code || resp.end_code == Some(0));
        let original_data = resp.data.clone();

    // write bits (booleans) instead of write_nibbles
    let bools: Vec<bool> = nibble_values.iter().map(|&b| b != 0u8).collect();
    let _ = client.write_bits(m_device, &bools).await.expect("write_bits");

        // read back
        let read_raw2 = melsec_mc::transport::send_and_recv_tcp(&client.target.addr, &read_payload, timeout).await.expect("verify read send/recv");
        let resp2 = melsec_mc::response::McResponse::new(&read_raw2);
        assert!(!resp2.has_end_code || resp2.end_code == Some(0));

        // parse response to compare nibble values
        let parse_params = serde_json::json!({
            "data_blocks": [{ "count": 20u64 }],
            "start_addr": addr as u64,
            "device_code": dev.device_code_q() as u64,
            "count": 20u64
        });
        let parsed = read_spec.parse_response(&parse_params, &resp2.data).expect("parse response");
        let db = parsed.get("data_blocks").and_then(|v| v.as_array()).expect("data_blocks array");
        let vals = db[0].as_array().unwrap();
        // nibble values are returned as booleans (non-zero -> true)
        for (i, val) in vals.iter().enumerate() {
            let is_nonzero = val.as_bool().unwrap_or(false);
            let expected_nonzero = i % 2 == 0;
            assert_eq!(is_nonzero, expected_nonzero, "dev1 M nibble mismatch at {}", i);
        }

        // restore original by writing back original bytes via low-level transport (safe restore using same request)
        // Build a raw write request by reusing the write spec and request data from original parse if possible.
        // For simplicity, if original_data length matches expected, write back using write_bits parsed values.
        // Attempt to decode original into booleans
        let orig_parsed = read_spec.parse_response(&parse_params, &original_data).ok();
        if let Some(orig_json) = orig_parsed {
            if let Some(db2) = orig_json.get("data_blocks").and_then(|v| v.as_array()) {
                let vals2 = db2[0].as_array().unwrap();
                let bools: Vec<bool> = vals2.iter().map(|n| n.as_bool().unwrap_or(false)).collect();
                let _ = client.write_bits(m_device, &bools).await;
            }
        }
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    });

    let handle2 = tokio::spawn(async move {
    let client = build_client_for(&dev2_ip, dev2_port, 0u8).with_client_name("parallel_dev2");

        // M1100: write 20 nibbles
        let m_device = "M1100";
        let nibble_values: Vec<u8> = (0..20).map(|i| if i % 2 == 0 { 2u8 } else { 0u8 }).collect();

        let (dev, addr) = parse_device_and_address(m_device).expect("parse device");
        let read_params = create_read_bits_params(m_device, 20);
        let reg = GLOBAL_COMMAND_REGISTRY.get().expect("global registry");
        let read_spec = reg.get(Command::ReadBits).expect("read_bits spec");
        let read_data = read_spec.build_request(&read_params, Some(client.plc_series)).expect("build read request");
        let read_payload = McRequest::new().with_access_route(client.target.access_route.clone()).with_request_data(read_data).build();
        let timeout = if client.monitoring_timer > 0 { Some(Duration::from_secs(client.monitoring_timer as u64)) } else { None };
        let read_raw = melsec_mc::transport::send_and_recv_tcp(&client.target.addr, &read_payload, timeout).await.expect("initial read send/recv");
        let resp = melsec_mc::response::McResponse::new(&read_raw);
        assert!(!resp.has_end_code || resp.end_code == Some(0));
        let original_data = resp.data.clone();

    // write bits (booleans) instead of write_nibbles
    let bools: Vec<bool> = nibble_values.iter().map(|&b| b != 0u8).collect();
    let _ = client.write_bits(m_device, &bools).await.expect("write_bits");

        // read back
        let read_raw2 = melsec_mc::transport::send_and_recv_tcp(&client.target.addr, &read_payload, timeout).await.expect("verify read send/recv");
        let resp2 = melsec_mc::response::McResponse::new(&read_raw2);
        assert!(!resp2.has_end_code || resp2.end_code == Some(0));

        let parse_params = serde_json::json!({
            "data_blocks": [{ "count": 20u64 }],
            "start_addr": addr as u64,
            "device_code": dev.device_code_q() as u64,
            "count": 20u64
        });
        let parsed = read_spec.parse_response(&parse_params, &resp2.data).expect("parse response");
        let db = parsed.get("data_blocks").and_then(|v| v.as_array()).expect("data_blocks array");
        let vals = db[0].as_array().unwrap();
        for (i, val) in vals.iter().enumerate() {
            let is_nonzero = val.as_bool().unwrap_or(false);
            let expected_nonzero = i % 2 == 0;
            assert_eq!(is_nonzero, expected_nonzero, "dev2 M nibble mismatch at {}", i);
        }

        // restore original
        let orig_parsed = read_spec.parse_response(&parse_params, &original_data).ok();
        if let Some(orig_json) = orig_parsed {
            if let Some(db2) = orig_json.get("data_blocks").and_then(|v| v.as_array()) {
                let vals2 = db2[0].as_array().unwrap();
                let bools: Vec<bool> = vals2.iter().map(|n| n.as_bool().unwrap_or(false)).collect();
                let _ = client.write_bits(m_device, &bools).await;
            }
        }
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    });

    // wait both
    let r1 = handle1.await.expect("task1 panicked");
    let r2 = handle2.await.expect("task2 panicked");
    r1.expect("dev1 failed");
    r2.expect("dev2 failed");
}
