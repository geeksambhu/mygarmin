# Remote MCP boundary

Local stdio is the simplest connection. The optional Streamable HTTP server binds to loopback and requires a separate origin bearer secret. Do not expose that origin directly to the internet.

For remote ChatGPT use, place an owner-restricted OAuth gateway in front of the origin. The documented Cloudflare design uses a Cloudflare MCP Portal with Managed OAuth and an Access policy restricted to the installation owner. Cloudflare authenticates the assistant user; a distinct origin bearer authenticates the Portal to MyGarmin. The Garmin Personal API key remains only in MyGarmin's local secret storage.

Before connecting an assistant, verify all of the following for your own deployment:

1. The Pi origin is reachable only through the configured tunnel or private route, and remains bound to loopback.
2. The gateway requires OAuth and its allow policy admits only the intended owner.
3. A request to the origin without the upstream bearer is rejected.
4. MCP initialization, `tools/list`, and a small read-only tool call succeed through the gateway.
5. A non-owner identity is rejected by the gateway.

Do not enter a Garmin key in the gateway, an MCP tool argument, or an AI chat. The gateway setup and ChatGPT connection are separate from installing this skill and the Rust executable. ChatGPT custom connector availability depends on current account and workspace controls. This project has not been verified against a live Cloudflare account or ChatGPT connection.

Official references: [Cloudflare MCP Server Portals](https://developers.cloudflare.com/cloudflare-one/access-controls/ai-controls/mcp-portals/) and [OpenAI MCP authentication](https://developers.openai.com/plugins/build/auth).
