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
3. In Cloudflare Zero Trust, create an MCP Portal on the intended public assistant hostname. Add an Access policy that allows only the owner's verified identity. Enable Managed OAuth for non-browser MCP clients (it is enabled by default on new portals, but verify the setting).
4. Add the MyGarmin origin as an upstream remote HTTP MCP server at `/mcp`. Configure upstream authentication as `Bearer` with the exact random origin credential that matches the Pi's protected secret file. Leave per-user upstream OAuth disabled because MyGarmin has no upstream OAuth provider; the Portal is the owner-authentication boundary.
5. Keep `Require user auth` enabled only for servers that actually implement their own OAuth. For MyGarmin, use the Portal's Access user policy and origin bearer together; do not make the origin unauthenticated.
6. Add the exact origin host to `MYGARMIN_ALLOWED_HOSTS`. Add an origin value to `MYGARMIN_ALLOWED_ORIGINS` only if the MCP Portal sends an `Origin` header and its documented value is known. The application rejects origins by default and never accepts wildcard host/origin entries.
7. Validate that unauthenticated direct origin requests fail, an authenticated MCP initialize and `tools/list` succeed, and the Portal refuses identities outside the owner's Access policy. Then connect ChatGPT to the Portal `/mcp` endpoint and test the OAuth flow from the actual account and client surface.

Cloudflare MCP Portals support 2025 Streamable HTTP clients as well as the newer stateless protocol. Managed OAuth is the Portal flow for non-browser MCP clients; Cloudflare documents an authorization-code flow and token renewal. The Portal's OAuth authenticates the assistant user to Cloudflare; its configured upstream bearer credential authenticates Cloudflare to this single-user MyGarmin instance. This is a personal deployment design, not a multi-user Garmin service.

The loopback-only MyGarmin listener is compatible with a public-hostname Tunnel ingress that forwards to `http://127.0.0.1:18787`; `/mcp` remains protected by the required origin bearer. Do not choose the Portal's private-hostname/Gateway route for this listener as-is: that route connects to a private address and cannot reach a loopback-only bind. Supporting a private Gateway route would require a separately reviewed listener or local proxy design. Cloudflare documents private MCP upstreams through Tunnel and Gateway, but this installation has not been configured or live-tested with that feature.

Do not enable Managed OAuth on a standalone Access application in front of the MyGarmin origin. Cloudflare's direct Access integration expects the origin MCP server to validate the `Cf-Access-Jwt-Assertion` header; MyGarmin instead validates its dedicated upstream bearer token. Enable Managed OAuth on the MCP Portal and configure the bearer on its upstream MyGarmin server entry. This keeps the two authentication layers compatible.

This guide describes the deployment pattern; it does not assert that any particular Cloudflare account, Tunnel, MCP Portal, or ChatGPT connection is configured or live-tested. Keep each deployment's origin route and owner-only Portal policy private, and verify them before exposing the endpoint.

Do not place a browser-login page or Access redirect in front of the upstream MCP route. Use the MCP Portal's OAuth flow for clients and Access identity policy at the Portal. Do not forward Garmin credentials through Cloudflare or put them in tunnel arguments, DNS, or Portal URLs.

References, reviewed 2026-12-15: [Cloudflare MCP Server Portals](https://developers.cloudflare.com/agents/model-context-protocol/cloudflare/mcp-portal/), [Cloudflare Managed OAuth](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/managed-oauth/), [Cloudflare private MCP upstreams](https://developers.cloudflare.com/changelog/post/2026-09-22-private-mcp-servers/), [Cloudflare Tunnel](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/), [OpenAI MCP authentication](https://developers.openai.com/plugins/build/auth).
