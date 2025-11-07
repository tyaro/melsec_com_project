use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

pub type DeviceKey = String; // e.g. "D:100"
pub type Word = u16;

#[derive(Debug, Default)]
pub struct DeviceMap {
    inner: HashMap<DeviceKey, Vec<Word>>,
}

impl DeviceMap {
    pub fn new() -> Self {
        Self { inner: HashMap::new() }
    }

    pub fn set_words(&mut self, key: &str, addr: usize, words: &[Word]) {
        let vec = self.inner.entry(key.to_string()).or_insert_with(Vec::new);
        if vec.len() < addr + words.len() {
            vec.resize(addr + words.len(), 0);
        }
        vec[addr..addr + words.len()].copy_from_slice(words);
    }

    pub fn get_words(&self, key: &str, addr: usize, count: usize) -> Vec<Word> {
        match self.inner.get(key) {
            Some(vec) => {
                let mut out = Vec::with_capacity(count);
                for i in 0..count {
                    out.push(*vec.get(addr + i).unwrap_or(&0));
                }
                out
            }
            None => vec![0; count],
        }
    }
}

#[derive(Clone)]
pub struct MockServer {
    store: Arc<RwLock<DeviceMap>>,
}

impl MockServer {
    pub fn new() -> Self {
        Self { store: Arc::new(RwLock::new(DeviceMap::new())) }
    }

    /// Programmatic helpers for tests and programmatic control
    pub async fn set_words(&self, key: &str, addr: usize, words: &[Word]) {
        let mut store = self.store.write().await;
        store.set_words(key, addr, words);
    }

    pub async fn get_words(&self, key: &str, addr: usize, count: usize) -> Vec<Word> {
        let store = self.store.read().await;
        store.get_words(key, addr, count)
    }

    /// Start a simple TCP listener. This is a minimal placeholder that accepts connections
    /// and logs incoming bytes. Protocol parsing and response wiring to `melsec_mc` parser
    /// will be implemented iteratively.
    pub async fn run_listener(self, bind: &str) -> anyhow::Result<()> {
        tracing::info!(%bind, "mock server binding");
        let listener = tokio::net::TcpListener::bind(bind).await?;
        loop {
            let (mut socket, peer) = listener.accept().await?;
            let store = self.store.clone();
            tokio::spawn(async move {
                tracing::info!(%peer, "accepted connection");
                let mut buf = vec![0u8; 4096];
                loop {
                    match socket.readable().await.map_err(|e| anyhow::anyhow!(e)) {
                        Ok(_) => match socket.try_read(&mut buf) {
                            Ok(0) => {
                                tracing::info!(%peer, "connection closed");
                                break;
                            }
                            Ok(n) => {
                                tracing::info!(peer = %peer, bytes = n, "received bytes (placeholder)");
                                // TODO: parse with melsec_mc::parser and respond accordingly
                                // For now, echo nothing and continue
                            }
                            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                            Err(e) => { tracing::error!(%e, "read error"); break; }
                        },
                        Err(e) => { tracing::error!(%e, "readable await error"); break; }
                    }
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn set_get_words_roundtrip() {
        let s = MockServer::new();
        s.set_words("D", 0, &[0x1234u16, 0x5678u16]).await;
        let got = s.get_words("D", 0, 2).await;
        assert_eq!(got, vec![0x1234u16, 0x5678u16]);
    }
}
