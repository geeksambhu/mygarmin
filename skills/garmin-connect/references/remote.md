# Remote MCP boundary

Local stdio is the simplest connection. The optional Streamable HTTP server binds to loopback and validates Cloudflare Access's signed `Cf-Access-Jwt-Assertion` before any private MCP request. Do not expose the origin listener directly to the internet.

For remote ChatGPT use, route the hostname through Cloudflare Tunnel to `127.0.0.1:18788` and protect it with a Cloudflare Access MCP server application using Managed OAuth. Restrict the Access policy to the installation owner. MyGarmin validates the assertion signature, issuer, audience, expiry, not-before time, token type, and exact configured owner subject. Cloudflare authenticates the assistant user; the Garmin Personal API key remains only in MyGarmin's local secret file.

Before connecting an assistant, verify all of the following for your own deployment:

1. The Pi origin is reachable only through the configured tunnel or private route, and remains bound to loopback.
2. Managed OAuth is enabled and the Access allow policy admits only the intended owner.
3. A request without a valid Cloudflare assertion is rejected; a different owner subject is forbidden.
4. MCP initialization, `tools/list`, and a small read-only tool call succeed through the gateway.
5. A non-owner identity is rejected by the gateway.

Do not enter a Garmin key in the gateway, an MCP tool argument, or an AI chat. The gateway setup and ChatGPT connection are separate from installing this skill and the Rust executable. ChatGPT custom connector availability depends on current account and workspace controls. This project has not been verified against a live Cloudflare account or ChatGPT connection.

Official references: [Cloudflare Managed OAuth](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/managed-oauth/), [Cloudflare Access JWT validation](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/validating-json/), and [OpenAI MCP authentication](https://developers.openai.com/plugins/build/auth).
