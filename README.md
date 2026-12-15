# mygarmin

**Your Garmin data. Your infrastructure. Your assistant.**

Privacy-first Garmin Connect Personal API client, MCP stdio server, CLI, and Agent Skill. MIT licensed. Independent project; not affiliated with or endorsed by Garmin.

> Early preview: this build supports local stdio MCP and a limited documented Garmin read surface. Remote Streamable HTTP/OAuth, historical storage, broad metric coverage, and live Garmin verification remain incomplete. Do not expose this process to the internet.

## What works today

- Hidden terminal entry for a Garmin Personal API key, followed by a live profile check.
- OS credential-store support for the Garmin API key; systemd/container deployments can use a permission-restricted secret file. Access tokens stay in memory and renew after HTTP 401.
- Read-only Garmin requests for daily summaries, sleep, activity search, and activity details.
- Official `rmcp` MCP stdio transport with typed tool schemas for those operations plus connection status and capability discovery.
- Synthetic demo output with explicit demo markers.
- No health-data cache or telemetry.

## Quick start

Install Rust 2024 toolchain, then:

```sh
cargo install --git https://github.com/geeksambhu/mygarmin --tag v0.1.0-alpha.1 --locked mygarmin
mygarmin init
mygarmin doctor
mygarmin today --json
```

Garmin displays a Personal API key once. Create one from Garmin Connect's [Personal API Key page](https://connect.garmin.com/modern/settings/personal-api-key), then enter it at the hidden prompt. Details: [Garmin API key setup](docs/garmin-api-key.md).

Try synthetic output without credentials:

```sh
cargo run -p mygarmin -- demo
```

## MCP clients

Run `mygarmin serve --stdio` from an MCP-compatible client. See [Codex](docs/codex.md) and [Claude](docs/claude.md). The local server does not open a port. `mygarmin serve --http` is disabled until owner-only OAuth is implemented.

Tools: `get_connection_status`, `get_capabilities`, `get_daily_summary`, `get_sleep`, `get_activities`, `get_activity`, `get_activity_workouts`, and `get_health_metrics`.

## Agent Skill

Install the workflow instructions with:

```sh
npx skills add geeksambhu/mygarmin --skill mygarmin
```

The skill does not install the Rust executable or connect an MCP server. See [skills guide](docs/skills.md).

## Architecture

```mermaid
flowchart LR
  A[ChatGPT, Claude, Codex] -->|local stdio MCP| B[mygarmin]
  C[CLI] --> B
  B -->|Personal API key exchange| D[Garmin OAuth access token]
  B -->|Bearer token, read only| E[Garmin Connect Personal API]
  F[Agent Skill] -. setup and query guidance .-> A
```

The key authenticates the local server to Garmin. It is never an MCP tool argument. The assistant receives returned Garmin data, which then falls under that assistant's data-handling policies.

## API coverage

Only metrics returned by documented operations and recorded by the user's device/account can be queried. Responses retain Garmin's documented payload shape, with location fields removed from activity responses. See [metrics matrix](docs/metrics.md) and [research](docs/research.md).

Measurement values remain in Garmin's units; the selected display-unit preference is reported as metadata and `values_converted` remains false.

## Security and limitations

- Local read-only design, default stdio transport, no telemetry, no persisted health records.
- On macOS and Windows, `mygarmin auth login` stores the key in the OS credential store. On headless Linux, provide a `MYGARMIN_API_KEY_FILE` file readable only by the service account (mode `0600`).
- Remote HTTP is intentionally disabled until an OAuth 2.1 provider can enforce owner-only authorization, audience/resource binding, PKCE, and token validation.
- The Garmin Personal API is for an individual's own data, not a hosted multi-user commercial service. This server is not Garmin-certified.
- GPS, route and location fields are recursively stripped from ordinary activity responses. Precise location access is not implemented.

Read [security model](docs/security.md), [privacy](docs/privacy.md), and [known limitations](docs/troubleshooting.md).

The measured local binary size and startup baseline are in [performance notes](docs/performance.md). Raspberry Pi and server memory benchmarks are not yet available.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
```

Live Garmin tests are not part of CI and have not been run.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Never submit Garmin keys, tokens, activity exports, or real health records.

## License

MIT. See [LICENSE](LICENSE).
