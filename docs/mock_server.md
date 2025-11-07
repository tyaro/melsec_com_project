# Mock server (melsec_mc_mock)

This document describes the minimal mock PLC server included in the workspace.

Overview
- The mock server provides a programmatic `DeviceMap` (word storage keyed by device name) and
  a simple TCP listener placeholder.
- The implementation is intentionally minimal; the next steps are wiring the existing
  `melsec_mc` parser/response builders to accept MC payloads and return protocol-correct replies.

Quick start

```bash
cargo run -p melsec_mc_mock --bin mock-server -- --listen 127.0.0.1:5000
```

Programmatic API (tests)
- `melsec_mc_mock::MockServer::new()`
- `set_words(&self, key: &str, addr: usize, words: &[u16])`
- `get_words(&self, key: &str, addr: usize, count: usize) -> Vec<u16>`
