# Cloudflare Tunnel and owner OAuth

Remote HTTP access uses Cloudflare Tunnel and Cloudflare Access Managed OAuth. MyGarmin validates the signed `Cf-Access-Jwt-Assertion` at the origin, including RS256 signature, issuer, audience, expiry, not-before time, application token type, and the configured stable owner subject. It rejects requests from any other Access identity. The Garmin API key remains local to MyGarmin.

The user's ChatGPT OAuth token is opaque and handled by Cloudflare Access. Cloudflare resolves it and sends its signed assertion to the origin. MyGarmin never accepts an unsigned identity header, static origin password, or Garmin credential as remote authorization.

## Requirements

- A Cloudflare account, active domain zone, Zero Trust Access application, and an existing Tunnel connector on the Raspberry Pi.
- The MyGarmin service installed at `/opt/mygarmin` and bound to `127.0.0.1:18788`.
- One Access policy restricted to the owner's verified identity.
- ChatGPT web access and a plan/workspace that permits adding a custom MCP server. See [ChatGPT setup](chatgpt.md).

## Configure Cloudflare

1. In Zero Trust, open Networks → Tunnels. Add a public hostname route to the existing Tunnel, targeting `http://127.0.0.1:18788`. Preserve other routes and DNS records.
2. Create a Cloudflare Access MCP server application for that hostname. Add an `Allow` policy for only the owner's verified identity. Remove broad `Everyone` or unrestricted policies.
3. Enable Managed OAuth on the MCP server application. Limit dynamically registered client redirect URIs to the exact current ChatGPT callback URI shown by ChatGPT's custom MCP server setup. Do not use a wildcard.
4. Use the short access-token lifetime and a reasonable grant duration. Cloudflare re-evaluates Access policy when a client refreshes its token.
5. Copy the Access team domain, application AUD tag, and the owner's stable Access subject into the private service environment file at `/opt/mygarmin/mygarmin.env`. These are private deployment values. MyGarmin builds the signing-key URL from the validated team domain and never follows redirects.
6. Configure `MYGARMIN_PUBLIC_URL` as the canonical HTTPS origin with no path or trailing slash. Keep that origin's protected-resource metadata reachable so ChatGPT can discover authorization.
7. Verify that the Access MCP application protects `/mcp`, accepts its own OAuth discovery endpoints, and that direct origin requests cannot bypass Access. A Tunnel alone does not validate Access tokens.

The public resource metadata endpoint is `/.well-known/oauth-protected-resource`. Cloudflare Managed OAuth publishes authorization-server metadata for the protected MCP server application. MyGarmin returns a `401` challenge pointing to its resource metadata whenever the assertion is absent or invalid. MCP data requests always require the configured owner subject.

## Start and verify

After the Garmin key and private environment are configured, enable the service with `sudo systemctl enable --now mygarmin`. The service listens only on loopback. The existing `cloudflared` connector reaches it through the configured local route; no router port forwarding is needed. Verify `/healthz`, protected-resource metadata, OAuth discovery, and a complete ChatGPT OAuth connection before treating remote access as live.

Cloudflare Access assertion keys rotate. MyGarmin fetches the fixed `https://<team>.cloudflareaccess.com/cdn-cgi/access/certs` endpoint over verified TLS, caches the bounded key set for one hour, and refreshes when the `kid` is unknown. Verification fails closed when keys are unavailable. `MYGARMIN_ACCESS_OWNER_SUBJECT` uses the stable `sub` claim; Cloudflare documents it as the identity's unique subject for that account. If that identity is removed and re-added, update the private setting.

This is a single-owner personal deployment pattern. It has not been verified with a live Cloudflare dashboard or ChatGPT account until an operator completes the setup and tests the actual OAuth flow.

References reviewed 2026-12-15: [Cloudflare Managed OAuth](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/managed-oauth/), [Cloudflare Access JWT validation](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/validating-json/), [Cloudflare Access application token](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/application-token/), [Cloudflare Tunnel](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/), [OpenAI MCP authentication](https://developers.openai.com/plugins/build/auth).
