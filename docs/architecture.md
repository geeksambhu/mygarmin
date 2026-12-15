# Architecture

MyGarmin builds one Rust executable from a small Cargo workspace. The `garmin-client` library owns the fixed-host Personal API client, key exchange, token lifecycle, rate-aware bounded requests, and documented endpoint mapping. The `mygarmin-storage` library owns the encrypted SQLite cache, keyed indexes, migrations, expiry, and purge operations. The `mygarmin` application owns CLI orchestration, configuration/credential handling, MCP tool schemas, response envelopes, stdio transport, and authenticated Streamable HTTP. HTTP binds to loopback by default; Compose uses a guarded container bind and publishes only on host loopback.

```mermaid
flowchart LR
  CLI[CLI] --> App[mygarmin application]
  Local[MCP client] -->|stdio| App
  ChatGPT[ChatGPT] -->|OAuth 2.0 / PKCE| Access[Cloudflare Access Managed OAuth]
  Access -->|signed assertion through Tunnel| HTTP[Loopback HTTP /mcp]
  HTTP --> App
  App --> Client[garmin-client]
  App --> Cache[mygarmin-storage]
  Cache -->|encrypted SQLite| DB[(local cache)]
  Client -->|Garmin key exchange| Garmin[Garmin Personal API]
  App -->|redacted result| Local
  App -->|tool result| ChatGPT
```

The app uses the official `rmcp` SDK. `garmin-client` uses a shared `reqwest` client, rustls, redirects disabled, request timeouts, a two MiB Garmin response cap, a four-request concurrency limit, and an async token mutex for refresh deduplication. API-key input is hidden; key material is wrapped with `secrecy` and never serialized into the preference file. Configured IANA timezone is used for local date interpretation.

The Garmin host and paths are constants. MCP inputs cannot choose a URL, SQL query, file path, or shell command. Activity responses recursively remove recognized location and device-identifying keys before they are returned or cached. The cache is opt-in for existing installs; it stores encrypted JSON with an opaque keyed lookup index. It has per-query expiry and purge operations. There is no scheduled synchronization yet. Local descriptive analytics operate only on an allowlist of fields in Garmin's V2 daily summary response; formulas and missing-data behavior are documented in [analytics](analytics.md). Cloudflare Access runs Managed OAuth; the Rust HTTP origin validates its signed assertion and only accepts the configured owner subject. External Cloudflare and ChatGPT setup is not live-verified yet.
