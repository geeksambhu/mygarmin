# Architecture

MyGarmin is a single Rust executable built from a small Cargo workspace package. `main.rs` owns CLI orchestration and local configuration/credential handling. `mcp.rs` owns MCP tool registration, typed schemas, response envelopes, and stdio transport. `garmin.rs` owns the fixed-host Personal API client, key exchange, access-token lifecycle, bounded response reading, and documented endpoint mapping.

```mermaid
flowchart LR
  CLI[CLI] --> Core[MyGarmin process]
  MCP[MCP client] -->|stdio / rmcp| Core
  Core -->|OS keychain or restricted secret file| Secret[Garmin Personal API key]
  Core -->|fixed HTTPS host, read-only requests| Garmin[Garmin Personal API]
  Core -->|redacted result| MCP
```

The client uses the official `rmcp` SDK, a shared `reqwest` client, rustls, redirects disabled, request timeouts, a two MiB Garmin response cap, and an async token mutex. API-key input is hidden; key material is wrapped with `secrecy` and never serialized into the preference file. Configured IANA timezone is used for local date interpretation.

The Garmin host and paths are constants. MCP inputs cannot choose a URL, SQL query, file path, or shell command. Activity responses recursively remove recognized location and device-identifying keys. No health-data cache, remote HTTP, OAuth, background sync, or derived analytics are implemented in this preview.
