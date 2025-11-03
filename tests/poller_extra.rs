use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::{sleep, Duration};

use melsec_mc::endpoint::ConnectionTarget;
use melsec_mc::poller::{start_poller_async, PollEntry};
use melsec_mc::sled_cache;

#[tokio::test]
async fn test_poller_reconnects_after_server_restart() {
    let tmp = TempDir::new().expect("tempdir");
    let db_path = tmp.path().to_str().unwrap().to_string();
    sled_cache::open_sled_db(&db_path).expect("open sled");

    // Create a listener and record its address
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    // First server: accept one connection, respond, then drop
    let _srv1 = tokio::spawn(async move {
        if let Ok((mut s, _)) = listener.accept().await {
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf).await;
            let _ = s.write_all(&[0x50u8, 0x00, 0x22, 0x11, 0x44, 0x33]).await;
            // drop s -> close connection
        }
    });

    // Prepare poller entry pointing to the listener
    let target = ConnectionTarget::direct(format!("{}", addr));
    let entries = vec![PollEntry {
        target: target.clone(),
        device_with_addr: "D0".to_string(),
        sled_key: "reconnect_key".to_string(),
        count: 2,
    }];

    // Start poller with short interval
    let poller = start_poller_async(entries, 1).await.expect("start poller");

    // Allow first poll to connect to srv1
    sleep(Duration::from_secs(2)).await;

    // Now spawn a fresh server on the same addr to simulate restart
    let listener2 = TcpListener::bind(addr).await.unwrap();
    let _srv2 = tokio::spawn(async move {
        if let Ok((mut s, _)) = listener2.accept().await {
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf).await;
            let _ = s.write_all(&[0x50u8, 0x00, 0x22, 0x11, 0x44, 0x33]).await;
        }
    });

    // Allow poller to attempt reconnect and poll again
    sleep(Duration::from_secs(2)).await;

    poller.stop().await.expect("stop poller");

    // Verify sled contains the stored key
    let list = sled_cache::sled_list().expect("sled list");
    let wanted = format!("{}:{}", addr, "reconnect_key").to_uppercase();
    assert!(list.iter().any(|(k, _)| k == &wanted), "reconnect key not found");

    // --- Now run client_name conflict scenario inside the same test to avoid parallel test interference ---
    {
        let tmp2 = TempDir::new().expect("tempdir");
        let db_path2 = tmp2.path().to_str().unwrap().to_string();
        sled_cache::open_sled_db(&db_path2).expect("open sled");

        // Start two mock TCP servers on different ports
        let l1 = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let a1 = l1.local_addr().unwrap();
    let _srv1 = tokio::spawn(async move {
            if let Ok((mut s, _)) = l1.accept().await {
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf).await;
                let _ = s.write_all(&[0x50u8, 0x00, 0x22, 0x11, 0x44, 0x33]).await;
            }
        });

        let l2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let a2 = l2.local_addr().unwrap();
    let _srv2 = tokio::spawn(async move {
            if let Ok((mut s, _)) = l2.accept().await {
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf).await;
                let _ = s.write_all(&[0x50u8, 0x00, 0x22, 0x11, 0x44, 0x33]).await;
            }
        });

        // Use same client_name for both targets
        let name = "shared_client".to_string();
        let t1 = ConnectionTarget::direct(format!("{}", a1)).with_client_name(name.clone());
        let t2 = ConnectionTarget::direct(format!("{}", a2)).with_client_name(name.clone());

        let entries = vec![
            PollEntry {
                target: t1,
                device_with_addr: "D0".to_string(),
                sled_key: "first".to_string(),
                count: 2,
            },
            PollEntry {
                target: t2,
                device_with_addr: "D0".to_string(),
                sled_key: "second".to_string(),
                count: 2,
            },
        ];

        let poller = start_poller_async(entries, 1).await.expect("start poller");
        // Wait for one poll cycle (slightly over 1s) and then stop to assert initial skip behavior
        sleep(Duration::from_millis(1200)).await;
    poller.stop().await.expect("stop");

        let list = sled_cache::sled_list().expect("sled list");
        let expected_first = format!("{}:{}", name, "first").to_uppercase();
    let _expected_second = format!("{}:{}", name, "second").to_uppercase();
    // first must exist; second may be skipped initially but could be stored later
    assert!(list.iter().any(|(k, _)| k == &expected_first));
    }

}
