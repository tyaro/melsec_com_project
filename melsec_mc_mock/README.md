# melsec_mc_mock

Lightweight mock PLC server for local testing of `melsec_mc` clients.

This crate provides a programmatic DeviceMap and a placeholder TCP listener. It is intended
to be extended to wire incoming MC payloads to the existing `melsec_mc` parser/response
builders and serve realistic protocol replies.

Usage (development):

```
cargo run -p melsec_mc_mock --bin mock-server -- --listen 127.0.0.1:5000
```

Admin HTTP API

The mock server exposes a minimal management HTTP API when started with the `--admin` option.
Start both the MC listener and the admin API with:

```powershell
cargo run -p melsec_mc_mock --bin mock-server -- --listen 127.0.0.1:5000 --admin 127.0.0.1:8000
```

Available endpoints (minimal):


- POST /api/sets
  - JSON body: { "key": "D", "addr": 0, "words": [4660, 22136] }
  - Effect: writes the provided words into the in-memory DeviceMap under the given key and address.

- GET /api/gets?key=D&addr=0&count=2
  - Returns: JSON array of words, e.g. [4660,22136]

- POST /api/clear
  - Effect: clears all stored device words from the DeviceMap.

Examples

PowerShell (set words):

```powershell
$body = '{"key":"D","addr":0,"words":[4660,22136]}'
Invoke-RestMethod -Method Post -Uri http://127.0.0.1:8000/api/sets -Body $body -ContentType 'application/json'
```

PowerShell (get words):

```powershell
Invoke-RestMethod -Method Get -Uri 'http://127.0.0.1:8000/api/gets?key=D&addr=0&count=2'
```

curl (clear):

```bash
curl -X POST http://127.0.0.1:8000/api/clear
```

Notes and limitations

- The admin API is intentionally minimal and intended for local test/CI use only. It accepts basic JSON and query parameters and returns simple status codes or JSON arrays.
- For more robust management (authentication, richer schema, routing), consider replacing the minimal implementation with an `axum`/`hyper`-based HTTP server; the codebase contains comments where this swap can be done.

See also: `docs/mock_server.md` (English) and `docs/mock_server_ja.md` (日本語) for more detailed guides.
