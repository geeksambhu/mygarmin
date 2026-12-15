# Remote authorization

MyGarmin HTTP uses a private, per-installation origin bearer credential. It does not implement an OAuth authorization server or accept ChatGPT OAuth tokens directly. The planned remote deployment uses Cloudflare MCP Portal Managed OAuth for the assistant-to-Portal relationship, plus a distinct fixed bearer secret for Portal-to-Pi requests.

1. Garmin Personal API key authenticates MyGarmin to Garmin.
2. Cloudflare Managed OAuth and an owner-only Access identity policy authorize the person and ChatGPT client to the Portal.
3. The Portal sends its configured origin bearer credential to this MyGarmin installation.

The Garmin key and Garmin access token are never returned to Cloudflare's MCP client or exposed as tools. The origin credential is not a user token and is only valid for the private upstream MCP route. If the Portal or its authorization policy is unavailable, remote assistant access is unavailable; local stdio remains separate.

The HTTP service is not ready for public exposure until an operator provisions a high-entropy secret, sets exact allowed hostnames, keeps the process loopback-bound, configures TLS and owner-only Cloudflare policy, and verifies the actual client flow. The current server returns a bearer challenge on `/mcp`; that is for the trusted upstream Portal credential, not the user OAuth flow. No live ChatGPT/Cloudflare compatibility test has been performed.

References: [MCP authorization specification](https://modelcontextprotocol.io/specification/2025-11-25/basic/authorization), [OpenAI remote MCP auth](https://developers.openai.com/plugins/build/auth), [Cloudflare MCP Portals](https://developers.cloudflare.com/agents/model-context-protocol/cloudflare/mcp-portal/).
