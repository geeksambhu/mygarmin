# Architecture

MyGarmin is one Rust executable built from a small Cargo workspace package. `main.rs` owns CLI orchestration and local configuration/credential handling. `mcp.rs` owns MCP tool registration, typed schemas, response envelopes, and stdio transport. `http.rs` owns the loopback Streamable HTTP transport, host/origin checks, health routes, and origin bearer gate. `garmin.rs` owns the fixed-host Personal API client, key exchange, access-token lifecycle, bounded response reading, and documented endpoint mapping.

```mermaid
flowchart LR
  CLI[CLI] --> Core[MyGarmin process]
  Local[MCP client] -->|stdio| Core
  ChatGPT[ChatGPT] -->|OAuth, owner policy| Portal[Cloudflare MCP Portal]
  Portal -->|static origin bearer, through Tunnel| HTTP[Loopback HTTP /mcp]
  HTTP --> Core
  Core -->|Garmin key exchange| Garmin[Garmin Personal API]
  Core -->|redacted result| Local
  Core -->|tool result| ChatGPT
```

The client uses the official `rmcp` SDK, a shared `reqwest` client, rustls, redirects disabled, request timeouts, a two MiB Garmin response cap, and an async token mutex. API-key input is hidden; key material is wrapped with `secrecy` and never serialized into the preference file. Configured IANA timezone is used for local date interpretation.

The Garmin host and paths are constants. MCP inputs cannot choose a URL, SQL query, file path, or shell command. Activity responses recursively remove recognized location and device-identifying keys. No health-data cache, background sync, or local analytics are implemented in this preview. The HTTP process does not implement OAuth; the Portal is a separately configured external authorization boundary and is not live-verified yet.
