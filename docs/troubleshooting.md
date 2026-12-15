# Troubleshooting

- MCP client sees no tools: confirm the executable path and `mygarmin serve --stdio`; stdout is reserved for JSON-RPC.
- Garmin says unauthorized: run `mygarmin auth status`; if the key expired or was revoked, create a replacement key and run `mygarmin auth rotate` in a private terminal.
- Secret file is rejected: it must be a regular file with no symlink and Unix mode `0600`.
- HTTP server exits at startup: `MYGARMIN_HTTP_BEARER_TOKEN_FILE` must point to a nonempty mode-`0600` file. HTTP refuses non-loopback binds.
- HTTP returns `401`: the Portal's upstream bearer credential must exactly match the protected origin token file. Do not add the Garmin key here.
- HTTP returns `403`: check the exact `Host` value in `MYGARMIN_ALLOWED_HOSTS`; if a request has `Origin`, configure only the exact origin expected or omit that header at the trusted server-to-server proxy.
- `/readyz` returns unavailable: verify the preference file and configured Garmin API-key secret file are readable to the service account.
- Demo: `mygarmin demo`; MCP demo: set `MYGARMIN_DEMO=1` in the server process environment.
- Remote access: Cloudflare Portal and ChatGPT compatibility have not been verified live. Review [Cloudflare setup](cloudflare-tunnel.md) and current Cloudflare account availability.
- No real Garmin credentials are needed for CI; live integration checks are opt-in.
