# Troubleshooting

- MCP client sees no tools: confirm the executable path and `mygarmin serve --stdio`; stdout is reserved for JSON-RPC.
- Garmin says unauthorized: run `mygarmin auth status`; if the key expired or was revoked, create a replacement key and run `mygarmin auth rotate` in a private terminal.
- Secret file is rejected: it must be a regular file with no symlink and Unix mode `0600`.
- HTTP server exits at startup: configure `MYGARMIN_PUBLIC_URL`, `MYGARMIN_ACCESS_TEAM_DOMAIN`, `MYGARMIN_ACCESS_AUD`, and `MYGARMIN_ACCESS_OWNER_SUBJECT` in the private service environment. Non-loopback binds require an explicit container opt-in.
- HTTP returns `401`: Cloudflare Access assertion is missing, expired, malformed, or has an incorrect issuer/audience. Confirm Managed OAuth is enabled and the protected-resource metadata is reachable.
- HTTP returns `403`: signed assertion is valid but does not identify the configured owner subject, or the MCP Host/Origin check failed. Verify Cloudflare Access policy and exact service URL.
- HTTP returns `503` during authentication: MyGarmin could not refresh Cloudflare's signing keys. Check Pi outbound HTTPS/DNS to the configured Cloudflare team domain; verification fails closed.
- `/readyz` returns unavailable: verify the preference file and configured Garmin API-key secret file are readable to the service account.
- Demo: `mygarmin demo`; MCP demo: set `MYGARMIN_DEMO=1` in the server process environment.
- Remote access: Cloudflare Managed OAuth and ChatGPT compatibility have not been verified live. Review [Cloudflare setup](cloudflare-tunnel.md) and current Cloudflare account availability.
- No real Garmin credentials are needed for CI; live integration checks are opt-in.
