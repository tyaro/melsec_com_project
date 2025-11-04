use crate::error::MelsecError;
use once_cell::sync::OnceCell;
use std::sync::RwLock;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::{sleep, Duration};

static SLED_DB: OnceCell<sled::Db> = OnceCell::new();
static SLED_CACHE: OnceCell<RwLock<std::collections::HashMap<String, u8>>> = OnceCell::new();

pub fn open_sled_db(path: &str) -> Result<(), MelsecError> {
    if SLED_DB.get().is_some() {
        return Ok(());
    }
    match sled::open(path) {
        Ok(db) => {
            let _ = SLED_DB.set(db);
            Ok(())
        }
        Err(e) => Err(MelsecError::Protocol(format!("sled open error: {}", e))),
    }
}

pub fn lookup_device_code_in_sled(name: &str) -> Option<u8> {
    if let Some(cache_lock) = SLED_CACHE.get() {
        let cache = cache_lock.read().unwrap();
        if let Some(b) = cache.get(&name.to_uppercase()) {
            return Some(*b);
        }
    }
    let db = SLED_DB.get()?;
    let key = name.to_uppercase();
    match db.get(key.as_bytes()) {
        Ok(Some(ivec)) => {
            let v = ivec.as_ref();
            let parsed = if v.len() == 1 {
                Some(v[0])
            } else if let Ok(s) = std::str::from_utf8(v) {
                let s = s.trim();
                if s.starts_with("0x") || s.starts_with("0X") {
                    u8::from_str_radix(&s[2..], 16).ok()
                } else {
                    s.parse::<u8>().ok()
                }
            } else {
                None
            };
            if let Some(code) = parsed {
                let cache =
                    SLED_CACHE.get_or_init(|| RwLock::new(std::collections::HashMap::new()));
                let mut w = cache.write().unwrap();
                w.insert(key, code);
                return Some(code);
            }
            None
        }
        _ => None,
    }
}

fn populate_cache_from_db() -> Result<(), MelsecError> {
    let db = SLED_DB
        .get()
        .ok_or(MelsecError::Protocol("sled DB not opened".into()))?;
    let mut map = std::collections::HashMap::new();
    for r in db.iter() {
        let (k, v) = r.map_err(|e| MelsecError::Protocol(format!("sled iter error: {}", e)))?;
        let key = String::from_utf8_lossy(&k).into_owned().to_uppercase();
        let code_opt = if v.len() == 1 {
            Some(v[0])
        } else if let Ok(s) = std::str::from_utf8(&v) {
            let s = s.trim();
            if s.starts_with("0x") || s.starts_with("0X") {
                u8::from_str_radix(&s[2..], 16).ok()
            } else {
                s.parse::<u8>().ok()
            }
        } else {
            None
        };
        if let Some(code) = code_opt {
            map.insert(key, code);
        }
    }
    let cache = SLED_CACHE.get_or_init(|| RwLock::new(std::collections::HashMap::new()));
    let mut w = cache.write().unwrap();
    *w = map;
    Ok(())
}

/// Handle returned when starting an async sled watcher.
pub struct SledWatcher {
    stop: Option<oneshot::Sender<()>>,
    handle: JoinHandle<()>,
}

impl SledWatcher {
    /// Signal the watcher to stop and await its termination.
    pub async fn stop(mut self) -> Result<(), MelsecError> {
        if let Some(s) = self.stop.take() {
            let _ = s.send(());
        }
        // awaiting the join handle; ignore join errors
        let _ = self.handle.await;
        Ok(())
    }
}

/// Start a background tokio task that polls sled DB every `interval_secs` seconds
/// and refreshes the in-memory cache. Returns a `SledWatcher` which can be
/// used to stop the task gracefully.
pub async fn start_sled_watcher_async(interval_secs: u64) -> Result<SledWatcher, MelsecError> {
    if SLED_DB.get().is_none() {
        return Err(MelsecError::Protocol("sled DB not opened".into()));
    }
    let (tx, mut rx) = oneshot::channel::<()>();
    // spawn a tokio task
    let handle = tokio::spawn(async move {
        loop {
            // attempt populate, ignore errors
            let _ = populate_cache_from_db();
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

pub fn sled_put(key: &str, value: &str) -> Result<(), MelsecError> {
    let db = SLED_DB
        .get()
        .ok_or(MelsecError::Protocol("sled DB not opened".into()))?;
    db.insert(key.to_uppercase().as_bytes(), value.as_bytes())
        .map_err(|e| MelsecError::Protocol(format!("sled insert error: {}", e)))?;
    db.flush()
        .map_err(|e| MelsecError::Protocol(format!("sled flush error: {}", e)))?;
    Ok(())
}

pub fn sled_remove(key: &str) -> Result<(), MelsecError> {
    let db = SLED_DB
        .get()
        .ok_or(MelsecError::Protocol("sled DB not opened".into()))?;
    db.remove(key.to_uppercase().as_bytes())
        .map_err(|e| MelsecError::Protocol(format!("sled remove error: {}", e)))?;
    db.flush()
        .map_err(|e| MelsecError::Protocol(format!("sled flush error: {}", e)))?;
    Ok(())
}

pub fn sled_list() -> Result<Vec<(String, String)>, MelsecError> {
    let db = SLED_DB
        .get()
        .ok_or(MelsecError::Protocol("sled DB not opened".into()))?;
    let mut out = Vec::new();
    for r in db.iter() {
        let (k, v) = r.map_err(|e| MelsecError::Protocol(format!("sled iter error: {}", e)))?;
        let key = String::from_utf8_lossy(&k).into_owned();
        let val = if let Ok(s) = std::str::from_utf8(&v) {
            s.to_string()
        } else {
            format!(
                "0x{}",
                v.iter()
                    .map(|b| format!("{:02X}", b))
                    .collect::<Vec<_>>()
                    .join("")
            )
        };
        out.push((key, val));
    }
    Ok(out)
}
