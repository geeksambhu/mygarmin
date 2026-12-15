# ChatGPT connection

ChatGPT connects to a remote MCP endpoint over HTTPS. MyGarmin's recommended personal deployment uses a Cloudflare MCP Portal as that endpoint. The Portal uses Cloudflare Managed OAuth and an Access policy limited to the owner's identity; it then sends a separate static bearer credential to the MyGarmin origin over Cloudflare Tunnel. MyGarmin does not implement an OAuth authorization server itself.

## Connect

1. Complete the Pi setup and the [Cloudflare Portal configuration](cloudflare-tunnel.md).
2. Confirm the public Portal URL serves the Portal's MCP endpoint at `/mcp`, requires OAuth, and rejects identities outside the owner-only policy.
3. In the ChatGPT app or developer settings, add a custom remote MCP server using the Portal HTTPS `/mcp` URL. Complete the OAuth browser flow when ChatGPT prompts.
4. Check that the connected tool list contains the MyGarmin tools. Ask for connection status first, then a small date-bounded query. Inspect output before relying on it.

The Garmin API key authenticates MyGarmin to Garmin and never goes to ChatGPT. The Portal origin credential authenticates Cloudflare to this one MyGarmin instance and is never a tool argument. Garmin data returned by tools becomes available to ChatGPT under the account's own data-handling policy.

OpenAI's current MCP documentation describes OAuth authorization-code with PKCE and supports Client ID Metadata Documents and dynamic client registration for servers implementing OAuth. In this design, Cloudflare MCP Portal provides the remote client OAuth layer. ChatGPT availability and custom connector controls can vary by account, plan, workspace policy, and client. Verify the current UI and eligibility in the account being used. Installing the Agent Skill does not install or connect a ChatGPT app.

No live ChatGPT/Cloudflare connection has been tested yet. See [OpenAI MCP authentication](https://developers.openai.com/plugins/build/auth), the [Cloudflare MCP Portal guide](https://developers.cloudflare.com/agents/model-context-protocol/cloudflare/mcp-portal/), and the [deployment guide](cloudflare-tunnel.md).
