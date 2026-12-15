# Cloudflare deployment

MyGarmin exposes Streamable HTTP on a loopback address and requires a separate origin bearer secret. It does **not** issue or validate end-user OAuth tokens. A Cloudflare MCP Portal is the intended ChatGPT entry point: it provides the OAuth login for MCP clients, and forwards a static bearer credential to the MyGarmin origin. These are separate trust relationships. The Garmin Personal API key stays on the Pi.

The portal URL is the endpoint a ChatGPT client connects to. The tunnel hostname is only the private origin route used by Cloudflare to reach the Pi. Keep the origin hostname out of public project files and restrict it to the portal path where the Cloudflare controls allow. A public URL by itself is never authentication.

## Requirements

- A Cloudflare account with an active domain zone and access to Zero Trust MCP Portals, Access policies, and Tunnel configuration.
- A 64-bit Raspberry Pi OS or Debian host with `cloudflared` installed and a dedicated tunnel credential.
- A configured MyGarmin service bound to `127.0.0.1:18787` with a random origin secret stored in a mode-0600 file readable only by the service account.
- A separate MCP Portal hostname. Do not point the portal hostname at the Pi tunnel; the portal hostname is managed by Cloudflare's MCP Portal product.

## Setup outline

1. Create a dedicated named Cloudflare Tunnel for MyGarmin. Do not change or reuse another service's tunnel configuration.
2. Route a dedicated origin hostname through that tunnel to `http://127.0.0.1:18787`. The origin listener itself remains loopback-only. Keep the hostname private in local deployment configuration.
3. In Cloudflare Zero Trust, create an MCP Portal on the intended public assistant hostname. Add an Access policy that allows only the owner's verified identity. Enable Managed OAuth for non-browser MCP clients.
4. Add the MyGarmin origin as an upstream remote HTTP MCP server at `/mcp`. Configure upstream authentication as `Bearer` with the exact random origin credential that matches the Pi's protected secret file. Leave per-user upstream OAuth disabled because MyGarmin has no upstream OAuth provider; the Portal is the owner-authentication boundary.
5. Keep `Require user auth` enabled only for servers that actually implement their own OAuth. For MyGarmin, use the Portal's Access user policy and origin bearer together; do not make the origin unauthenticated.
6. Add the exact origin host to `MYGARMIN_ALLOWED_HOSTS`. Add an origin value to `MYGARMIN_ALLOWED_ORIGINS` only if the MCP Portal sends an `Origin` header and its documented value is known. The application rejects origins by default and never accepts wildcard host/origin entries.
7. Validate that unauthenticated direct origin requests fail, an authenticated MCP initialize and `tools/list` succeed, and the Portal refuses identities outside the owner's Access policy. Then connect ChatGPT to the Portal `/mcp` endpoint and test the OAuth flow from the actual account and client surface.

Cloudflare's portal supports the 2025 Streamable HTTP MCP transport and non-browser OAuth authorization-code connections. Cloudflare currently labels Managed OAuth for MCP Portal as Beta. The portal's OAuth authenticates the assistant user to Cloudflare; its configured upstream bearer credential authenticates Cloudflare to this single-user MyGarmin instance. This is a personal deployment design, not a multi-user Garmin service. Check current product availability, account eligibility, and UI before setup; no live Portal/ChatGPT test has been completed yet.

Do not place a browser-login page or Access redirect in front of the upstream MCP route. Use the MCP Portal's OAuth flow for clients and Access identity policy at the Portal. Do not forward Garmin credentials through Cloudflare or put them in tunnel arguments, DNS, or Portal URLs.

References: [Cloudflare MCP Server Portals](https://developers.cloudflare.com/agents/model-context-protocol/cloudflare/mcp-portal/), [Cloudflare Managed OAuth](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/managed-oauth/), [Cloudflare Tunnel](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/), [OpenAI MCP authentication](https://developers.openai.com/plugins/build/auth).
