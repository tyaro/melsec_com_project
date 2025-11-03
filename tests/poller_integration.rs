use tempfile::TempDir;
use tokio::net::{TcpListener, UdpSocket};
use tokio::time::{sleep, Duration};

use melsec_mc::endpoint::ConnectionTarget;
use melsec_mc::poller::{start_poller_async, PollEntry};
use melsec_mc::sled_cache;

#[tokio::test]
async fn test_poller_writes_tcp_and_udp_entries_to_sled() {
    // Prepare temporary sled DB
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().to_str().unwrap().to_string();
    sled_cache::open_sled_db(&db_path).expect("open sled");

    // Start TCP mock server
    let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let tcp_addr = tcp_listener.local_addr().unwrap();

    let tcp_srv = tokio::spawn(async move {
        let (socket, _) = tcp_listener.accept().await.unwrap();
        // read once (request) then respond with two-word payload used in other tests
        let mut buf = vec![0u8; 1024];
        let _ = socket.readable().await;
        match socket.try_read(&mut buf) {
            Ok(_) | Err(_) => {
                let resp_payload = vec![0x50, 0x00, 0x22, 0x11, 0x44, 0x33];
                let _ = socket.try_write(&resp_payload);
            }
        }
        // keep the connection open a short while
        sleep(Duration::from_millis(500)).await;
    });

    // Start UDP mock server bound to an ephemeral port
    let udp_socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let udp_addr = udp_socket.local_addr().unwrap();

    let udp_srv = tokio::spawn(async move {
        let mut buf = vec![0u8; 4096];
        if let Ok((n, peer)) = udp_socket.recv_from(&mut buf).await {
            let _ = udp_socket.send_to(&[0x50u8, 0x00, 0x22, 0x11, 0x44, 0x33], &peer).await;
            let _ = n;
        }
    });

    // Build poll entries: both TCP and UDP, reading 2 words from device D
    let tcp_target = ConnectionTarget::direct(format!("{}", tcp_addr));
    let udp_target = ConnectionTarget::direct(format!("{}", udp_addr)).with_protocol(melsec_mc::endpoint::Protocol::Udp);

    let entries = vec![
        PollEntry {
            target: tcp_target,
            device_with_addr: "D0".to_string(),
            sled_key: "tcp_key".to_string(),
            count: 2,
        },
        PollEntry {
            target: udp_target,
            device_with_addr: "D0".to_string(),
            sled_key: "udp_key".to_string(),
            count: 2,
        },
    ];

    // Start poller, wait a bit, then stop
    let poller = start_poller_async(entries, 1).await.expect("start poller");
    // Allow one poll cycle
    sleep(Duration::from_secs(2)).await;
    poller.stop().await.expect("stop");

    // Wait for servers
    let _ = tcp_srv.await;
    let _ = udp_srv.await;

    // Check sled contents: keys are stored uppercased
    let list = sled_cache::sled_list().expect("sled list");
    // Expect at least tcp_key and udp_key entries
    let mut found_tcp = false;
    let mut found_udp = false;
    for (k, v) in list.into_iter() {
        if k == format!("{}:{}", tcp_addr, "tcp_key").to_uppercase() {
            found_tcp = true;
            let j: serde_json::Value = serde_json::from_str(&v).unwrap();
            assert!(j.get("value").is_some());
        }
        if k == format!("{}:{}", udp_addr, "udp_key").to_uppercase() {
            found_udp = true;
            let j: serde_json::Value = serde_json::from_str(&v).unwrap();
            assert!(j.get("value").is_some());
        }
    }
    assert!(found_tcp, "tcp entry not found in sled");
    assert!(found_udp, "udp entry not found in sled");
}
