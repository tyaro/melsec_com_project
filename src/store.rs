use crate::error::MelsecError;
use once_cell::sync::OnceCell;
use std::collections::HashMap;
use std::sync::RwLock;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::{sleep, Duration};

static STORE: OnceCell<RwLock<HashMap<String, String>>> = OnceCell::new();

/// Initialize an in-memory store. Path is accepted for API compatibility and ignored.
pub fn open_sled_db(_path: &str) -> Result<(), MelsecError> {
    let _ = STORE.get_or_init(|| RwLock::new(HashMap::new()));
    Ok(())
}

/// Put a value under key (case-insensitive — keys are uppercased)
pub fn sled_put(key: &str, value: &str) -> Result<(), MelsecError> {
    let store = STORE.get_or_init(|| RwLock::new(HashMap::new()));
    let mut w = store.write().unwrap();
    w.insert(key.to_uppercase(), value.to_string());
    Ok(())
}

pub fn sled_remove(key: &str) -> Result<(), MelsecError> {
    if let Some(store) = STORE.get() {
        let mut w = store.write().unwrap();
        w.remove(&key.to_uppercase());
    }
    Ok(())
}

pub fn sled_list() -> Result<Vec<(String, String)>, MelsecError> {
    let mut out = Vec::new();
    if let Some(store) = STORE.get() {
        let r = store.read().unwrap();
        for (k, v) in r.iter() {
            out.push((k.clone(), v.clone()));
        }
    }
    Ok(out)
}

/// Backwards-compat: lookup_device_code_in_sled returns None (no overrides supported in memstore)
pub fn lookup_device_code_in_sled(_name: &str) -> Option<u8> {
    None
}

/// Minimal watcher handle compatible with the old sled_cache::SledWatcher API.
pub struct SledWatcher {
    stop: Option<oneshot::Sender<()>>,
    handle: JoinHandle<()>,
}

impl SledWatcher {
    pub async fn stop(mut self) -> Result<(), MelsecError> {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
        let _ = self.handle.await;
        Ok(())
    }
}

/// Start a background watcher that periodically (every `interval_secs`) does
/// nothing but keeps API compatibility. Returns a SledWatcher which can be stopped.
pub async fn start_sled_watcher_async(interval_secs: u64) -> Result<SledWatcher, MelsecError> {
    let (tx, mut rx) = oneshot::channel::<()>();
    let handle = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = sleep(Duration::from_secs(interval_secs)) => continue,
                _ = &mut rx => break,
            }
        }
    });
    Ok(SledWatcher {
        stop: Some(tx),
        handle,
    })
}
