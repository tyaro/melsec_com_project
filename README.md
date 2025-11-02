# melsec_mc

Rust library skeleton for communicating with Mitsubishi PLCs over Ethernet (MC Protocol).

This repository currently provides:
- Async TCP transport (Tokio) and a small client wrapper
- Error types
- An example that shows how to connect and perform raw exchange

Note: High-level MC protocol frame encoding/decoding (batch-read, batch-write, etc.) is TODO.

## Quick start

1. Build:

```powershell
cargo build
```

2. Run example (adjust PLC IP/port and packet bytes):

```powershell
cargo run --example simple
```

## sled DB and watcher

You can optionally use an embedded sled DB to override device-code mappings at runtime.

- Open the DB from your program:

```rust
// open DB file (once)
melsec_mc::sled_cache::open_sled_db("C:\\path\\to\\kv.db")?;
```

- Start a background watcher (async) that refreshes the in-memory cache every N seconds and returns a handle you can stop:

```rust
// within an async context
let client = melsec_mc::MelsecClient::connect("192.168.1.40:4020").await?;
let watcher = client.start_sled_watcher(5).await?; // refresh every 5s

// later, to stop watcher gracefully
watcher.stop().await?;
```

## Next steps
- Implement MC Protocol framing helpers (subheader, command code, device code encoding)
- Add unit tests and integration tests with a PLC or simulator
- Add more high-level APIs: read_bits/read_words/write_bits/write_words
