# Architecture

MyGarmin builds one Rust executable from a small Cargo workspace. The `garmin-client` library owns the fixed-host Personal API client, key exchange, token lifecycle, rate-aware bounded requests, and documented endpoint mapping. The `mygarmin` application owns CLI orchestration, configuration/credential handling, MCP tool schemas, response envelopes, stdio transport, and loopback Streamable HTTP authorization. This boundary keeps Garmin transport independent from assistant and CLI concerns without introducing a crate for functionality the preview does not implement.

```mermaid
flowchart LR
  CLI[CLI] --> App[mygarmin application]
  Local[MCP client] -->|stdio| App
  ChatGPT[ChatGPT] -->|OAuth, owner policy| Portal[Cloudflare MCP Portal]
  Portal -->|static origin bearer, through Tunnel| HTTP[Loopback HTTP /mcp]
  HTTP --> App
  App --> Client[garmin-client]
  Client -->|Garmin key exchange| Garmin[Garmin Personal API]
  App -->|redacted result| Local
  App -->|tool result| ChatGPT
```

The app uses the official `rmcp` SDK. `garmin-client` uses a shared `reqwest` client, rustls, redirects disabled, request timeouts, a two MiB Garmin response cap, a four-request concurrency limit, and an async token mutex for refresh deduplication. API-key input is hidden; key material is wrapped with `secrecy` and never serialized into the preference file. Configured IANA timezone is used for local date interpretation.

The Garmin host and paths are constants. MCP inputs cannot choose a URL, SQL query, file path, or shell command. Activity responses recursively remove recognized location and device-identifying keys. There is no health-data cache or background sync. Local descriptive analytics operate only on an allowlist of fields in Garmin's V2 daily summary response; formulas and missing-data behavior are documented in [analytics](analytics.md). The HTTP process does not implement OAuth; the Portal is a separately configured external authorization boundary and is not live-verified yet. Encrypted storage, persistent history, and scheduled sync remain future work.
