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

Admin HTTP API

The mock server supports a minimal management HTTP API when started with the `--admin` option.
Start both the MC listener and the admin API with:

```bash
# start MC listener on 127.0.0.1:5000 and admin API on 127.0.0.1:8000
cargo run -p melsec_mc_mock --bin mock-server -- --listen 127.0.0.1:5000 --admin 127.0.0.1:8000
```

Endpoints (minimal):

- POST /api/sets
  - JSON body: { "key": "D", "addr": 0, "words": [4660, 22136] }
  - Effect: write provided words into the in-memory DeviceMap under the given key and address.

- GET /api/gets?key=D&addr=0&count=2
  - Returns: JSON array of words, e.g. [4660,22136]

- POST /api/clear
  - Effect: clears all stored device words from the DeviceMap.

Examples (curl)

```bash
# set words
curl -X POST -H "Content-Type: application/json" -d '{"key":"D","addr":0,"words":[4660,22136]}' http://127.0.0.1:8000/api/sets

# get words
curl 'http://127.0.0.1:8000/api/gets?key=D&addr=0&count=2'

# clear
curl -X POST http://127.0.0.1:8000/api/clear
```

Notes

- The admin API is minimal and intended for local testing/CI only. It does not provide authentication or advanced validation. Consider migrating to an HTTP framework (axum/hyper) for production-grade features.

See also: `docs/mock_server_ja.md` for a Japanese guide and `melsec_mc_mock/README.md` for quick usage notes.
