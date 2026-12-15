# mygarmin

**Your Garmin data, accessible to your AI assistant.**

Privacy-first Garmin Connect Personal API client, MCP stdio server, CLI, and Agent Skill. MIT licensed. Independent project; not affiliated with or endorsed by Garmin.

> Early preview: Garmin access covers a limited documented read surface. Local stdio is available without remote OAuth. Streamable HTTP requires Cloudflare Access Managed OAuth and a signed, owner-restricted Access assertion at the origin. ChatGPT and Cloudflare account setup still require private operator verification.

## What works today

- Hidden terminal entry for a Garmin Personal API key, followed by a live profile check.
- OS credential-store support for the Garmin API key; systemd/container deployments can use a permission-restricted secret file. Access tokens stay in memory and renew after HTTP 401.
- Read-only Garmin requests for daily summaries, sleep, bounded and filterable activity search, and activity details.
- Explicit local download of an original Garmin activity ZIP; route-bearing files require `--include-location` and are never returned through MCP.
- Official `rmcp` MCP stdio transport with typed tool schemas for those operations plus connection status and capability discovery.
- Synthetic demo output with explicit demo markers.
- Optional encrypted local cache with expiry and purge controls; no telemetry.
- Cloudflare Access Managed OAuth for remote MCP, with RS256 signature, issuer, audience, expiry, not-before, token type, and stable owner-subject verification.

## Quick start

Install Rust 2024 toolchain, then:

```sh
cargo install --git https://github.com/geeksambhu/mygarmin --tag v0.1.0-alpha.11 --locked mygarmin
mygarmin init
mygarmin doctor
mygarmin today --json
mygarmin metric vo2-max --days 28 --json
mygarmin trends resting-heart-rate --days 28 --json
mygarmin activities --days 7 --limit 20 --activity-type running --json
mygarmin export-activity 9001001 --include-location --output ./activity.zip
```

Garmin displays a Personal API key once. In Garmin Connect Web, open **Profile & Account → Settings → Personal API Key**, create the key, then enter it at the hidden prompt. Details: [Garmin API key setup](docs/garmin-api-key.md).

Try synthetic output without credentials:

```sh
cargo run -p mygarmin -- demo
MYGARMIN_DEMO=1 mygarmin trends steps --days 7 --json
```

## MCP clients

Run `mygarmin serve --stdio` from an MCP-compatible client. See [Codex](docs/codex.md) and [Claude](docs/claude.md). Remote HTTP requires Cloudflare Access Managed OAuth and origin-side signed assertion checks; see the [Cloudflare design and verification status](docs/cloudflare-tunnel.md). ChatGPT custom MCP connections require an eligible workspace and ChatGPT web; see [setup and eligibility details](docs/chatgpt.md). Do not expose the origin listener directly.

Tools: `get_connection_status`, `get_capabilities`, `get_athlete_profile`, `get_daily_summary`, `get_daily_summaries`, `get_weekly_report`, `get_trends`, `compare_periods`, `get_sleep`, `get_activities`, `get_activity`, `get_activity_workouts`, `get_activity_types`, `get_health_metrics`, and the explicit `get_menstrual_health` tool for cycle queries. `get_weekly_report`, `get_trends`, and `compare_periods` calculate descriptive summaries for seven documented daily fields, report coverage and missing observations, and never impute missing values; see [analytics formulas](docs/analytics.md).

## Agent Skill

Install the workflow instructions with:

```sh
DISABLE_TELEMETRY=1 npx skills add geeksambhu/mygarmin --skill garmin-connect
```

The skill does not install the Rust executable or connect an MCP server. See [skills guide](docs/skills.md).

## Architecture

```mermaid
flowchart LR
  A[Claude, Codex, local MCP clients] -->|local stdio MCP| B[mygarmin]
  C[ChatGPT] -->|OAuth 2.0 / PKCE| F[Cloudflare Access Managed OAuth]
  F -->|Access assertion via Tunnel| B
  D[CLI] --> B
  B -->|Personal API key exchange, read-only requests| E[Garmin Connect Personal API]
  G[Agent Skill] -. setup and query guidance .-> A
```

The key authenticates the local server to Garmin. It is never an MCP tool argument. The assistant receives returned Garmin data, which then falls under that assistant's data-handling policies.

## API coverage

Only metrics returned by documented operations and recorded by the user's device/account can be queried. Responses retain Garmin's documented payload shape, with location fields removed from activity responses. See [metrics matrix](docs/metrics.md) and [research](docs/research.md).

Measurement values remain in Garmin's units; the selected display-unit preference is reported as metadata and `values_converted` remains false.

## Security and limitations

- Local read-only design, default stdio transport, no telemetry, optional encrypted cache with explicit purge controls.
- On macOS and Windows, `mygarmin auth login` stores the key in the OS credential store. Linux uses a protected `MYGARMIN_API_KEY_FILE` (mode `0600`) for desktop and headless installs.
- Remote HTTP verifies Cloudflare Access assertions and the configured owner subject. Cloudflare Tunnel, owner policy, and ChatGPT OAuth still require private live configuration.
- The Garmin Personal API is for an individual's own data, not a hosted multi-user commercial service. This server is not Garmin-certified.
- GPS, route and location fields are recursively stripped from ordinary activity responses. The CLI's original ZIP export is a separate explicit opt-in (`--include-location`) and may contain precise routes; it writes a new private file and never sends it to an assistant.

Read [security model](docs/security.md), [privacy](docs/privacy.md), and [known limitations](docs/troubleshooting.md).

Measured binary size, startup, and Raspberry Pi 4 idle-server memory are recorded in [performance notes](docs/performance.md). The Pi benchmark used synthetic credentials and no Garmin requests.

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
