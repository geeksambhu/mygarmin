# Troubleshooting

- `Cannot read ... config`: run `mygarmin init` in a private terminal.
- Garmin rejects the API key: check expiration/revocation and run `mygarmin auth rotate` after creating a replacement key.
- Missing data: check Garmin sync and calendar date; empty response can mean no recorded record, not zero.
- MCP client sees no tools: confirm executable path and `serve --stdio`; stdout is reserved for JSON-RPC.
- Demo: `mygarmin demo`; MCP demo: set `MYGARMIN_DEMO=1` in the server process environment.
- CLI unavailable: dependency compilation needs the Cargo registry the first time. This environment lacked network access; build succeeded from a local cached registry.
- Remote use: unsupported; no tunnel or public proxy.

Do not paste credentials or private health response bodies into an issue.
