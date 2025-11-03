use crate::endpoint::{ConnectionTarget, Protocol};
use crate::error::MelsecError;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::{sleep, Duration};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};
use serde_json;
use crate::transport_adapter::Transport;

/// Configuration for a single polled item.
#[derive(Clone, Debug)]
pub struct PollEntry {
    pub target: ConnectionTarget,
    /// device string like "D100" or "M10"
    pub device_with_addr: String,
    /// sled key to store the polled value under
    pub sled_key: String,
    /// number of points to read (words or bits)
    pub count: u16,
}

/// Handle returned by start_poller_async. Call `stop().await` to stop the background task.
pub struct Poller {
    stop: Option<oneshot::Sender<()>>,
    handle: JoinHandle<()>,
}

impl Poller {
    /// Signal the poller to stop and wait for termination.
    pub async fn stop(mut self) -> Result<(), MelsecError> {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
        let _ = self.handle.await;
        Ok(())
    }
}

/// Start a background poller task that periodically polls the configured entries
/// and writes results into sled using `sled_cache::sled_put`.
///
/// - `entries`: list of items to poll
/// - `interval_secs`: polling interval in seconds
pub async fn start_poller_async(
    entries: Vec<PollEntry>,
    interval_secs: u64,
) -> Result<Poller, MelsecError> {
    let (tx, mut rx) = oneshot::channel::<()>();
    // spawn background task
    let handle = tokio::spawn(async move {
        // Map client_name (or addr fallback) -> concrete Transport enum
        let mut clients: HashMap<String, Transport> = HashMap::new();
        // Track explicit client_name -> addr mapping to detect conflicts
        let mut client_name_map: HashMap<String, String> = HashMap::new();

        loop {
            for e in entries.iter() {
                // parse device+address; skip on parse error
                let parsed = crate::device::parse_device_and_address(e.device_with_addr.as_str());
                if parsed.is_err() {
                    continue;
                }
                let (dev, addr) = parsed.unwrap();

                // key by logical client name when provided, otherwise fallback to addr
                let client_key = e
                    .target
                    .client_name
                    .clone()
                    .unwrap_or_else(|| e.target.addr.clone());

                // If an explicit client_name is provided, ensure it does not conflict
                if let Some(ref name) = e.target.client_name {
                    if let Some(existing_addr) = client_name_map.get(name) {
                        if existing_addr != &e.target.addr {
                            // conflict detected: skip this entry and log
                            println!(
                                "[POLL SKIP] client_name '{}' conflicts ({} != {}), skipping entry '{}'",
                                name, existing_addr, e.target.addr, e.sled_key
                            );
                            continue;
                        }
                    }
                }

                // Ensure a client is present for this logical client key. We attempt a connect
                // according to the target protocol and insert a concrete Transport enum.
                if !clients.contains_key(&client_key) {
                    match e.target.protocol {
                        Protocol::Tcp => {
                            if let Ok(c) = crate::transport::MelsecClient::connect_with_target(
                                &e.target,
                                Duration::from_secs(5),
                            )
                            .await
                            {
                                clients.insert(client_key.clone(), Transport::Tcp(c));
                                if let Some(ref name) = e.target.client_name {
                                    client_name_map.insert(name.clone(), e.target.addr.clone());
                                }
                            }
                        }
                        Protocol::Udp => {
                            if let Ok(c) = crate::udp_client::MelsecUdpClient::connect_with_target(
                                &e.target,
                                Duration::from_secs(5),
                            )
                            .await
                            {
                                clients.insert(client_key.clone(), Transport::Udp(c));
                                if let Some(ref name) = e.target.client_name {
                                    client_name_map.insert(name.clone(), e.target.addr.clone());
                                }
                            }
                        }
                    }
                }

                // If we have a client, run the same read/store flow regardless of concrete transport
                if let Some(client) = clients.get_mut(&client_key) {
                    let op_result = match dev.category {
                        crate::device::DeviceType::Bit => {
                            let fut = client.read_bits_for(dev.symbol_str(), addr, e.count);
                            match fut.await {
                                Ok(bits) => {
                                    let s = bits
                                        .into_iter()
                                        .map(|b| if b { "1" } else { "0" }.to_string())
                                        .collect::<Vec<_>>()
                                        .join(",");
                                    let stored_key = format!("{}:{}", &client_key, &e.sled_key);
                                    // construct JSON metadata
                                    let ts = SystemTime::now()
                                        .duration_since(UNIX_EPOCH)
                                        .map(|d| d.as_secs())
                                        .unwrap_or(0);
                                    let meta = serde_json::json!({
                                        "ts": ts,
                                        "protocol": format!("{:?}", e.target.protocol),
                                        "client": client_key.clone(),
                                        "sled_key": e.sled_key.clone(),
                                        "value": s,
                                    });
                                    let _ = crate::sled_cache::sled_put(&stored_key, &meta.to_string());
                                    println!(
                                        "[POLL STORE] {} {:?} {} => {}",
                                        &client_key, e.target.protocol, &stored_key, meta
                                    );
                                    Ok(())
                                }
                                Err(e) => Err(e),
                            }
                        }
                        _ => {
                            let fut = client.read_words_for(dev.symbol_str(), addr, e.count);
                            match fut.await {
                                Ok(words) => {
                                    let s = words
                                        .into_iter()
                                        .map(|w| format!("0x{:04X}", w))
                                        .collect::<Vec<_>>()
                                        .join(",");
                                    let stored_key = format!("{}:{}", &client_key, &e.sled_key);
                                    let ts = SystemTime::now()
                                        .duration_since(UNIX_EPOCH)
                                        .map(|d| d.as_secs())
                                        .unwrap_or(0);
                                    let meta = serde_json::json!({
                                        "ts": ts,
                                        "protocol": format!("{:?}", e.target.protocol),
                                        "client": client_key.clone(),
                                        "sled_key": e.sled_key.clone(),
                                        "value": s,
                                    });
                                    let _ = crate::sled_cache::sled_put(&stored_key, &meta.to_string());
                                    println!(
                                        "[POLL STORE] {} {:?} {} => {}",
                                        &client_key, e.target.protocol, &stored_key, meta
                                    );
                                    Ok(())
                                }
                                Err(e) => Err(e),
                            }
                        }
                    };

                    if op_result.is_err() {
                        let _ = clients.remove(&client_key);
                        // remove mapping for named clients if present
                        if let Some(ref name) = e.target.client_name {
                            client_name_map.remove(name);
                        }
                    }
                }
            }

            tokio::select! {
                _ = sleep(Duration::from_secs(interval_secs)) => continue,
                _ = &mut rx => break,
            }
        }
        // clean up clients on shutdown: drop map to close connections
    });

    Ok(Poller {
        stop: Some(tx),
        handle,
    })
}
