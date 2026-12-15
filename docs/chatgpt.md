# ChatGPT connection

ChatGPT connects to MyGarmin's HTTPS Streamable HTTP endpoint. The self-hosted deployment uses Cloudflare Access Managed OAuth as the authorization server and an owner-only Access policy. Access sends its signed assertion through Cloudflare Tunnel; MyGarmin validates signature, issuer, application audience, expiry, token type, and configured owner subject on every MCP request.

## Availability

As documented by OpenAI on 2026-12-15, custom MCP server connections are available on ChatGPT Business and Enterprise/Edu workspaces on the web. Workspace rules apply. On Business, only admins and owners can create and publish the connection. On Enterprise/Edu, admins and owners can create and test connections; an admin must grant creation permission to other members, and only admins or owners can publish. Custom MCP connections are not supported on mobile. If your account does not have an eligible workspace, the supported Cloudflare Tunnel deployment can still serve other MCP clients, but ChatGPT cannot be connected from that account until eligibility changes.

## Connect

1. Complete the Pi setup and the [Cloudflare Access configuration](cloudflare-tunnel.md).
2. In ChatGPT on the web, open **Plugins**, select **+**, then **Add custom MCP server**. Developer Mode is not required by the current connection workflow.
3. Enter a name such as `MyGarmin` and the server's public HTTPS `/mcp` URL. Choose OAuth authentication, review and acknowledge the risk warning, then select **Create as a plugin**.
4. Complete the Cloudflare Access OAuth browser flow. Install the resulting plugin, start a chat, type `@`, and select it. Confirm the discovered tools are read-only MyGarmin tools.
5. Ask for connection status first, then a small date-bounded query. Inspect the result before relying on it.

The Garmin API key authenticates MyGarmin to Garmin and never goes to ChatGPT. The signed Cloudflare Access assertion authorizes the owner to MyGarmin and is never an MCP tool argument. Garmin data returned by tools becomes available to ChatGPT under the account's own data-handling policy.

Cloudflare Access performs OAuth for the ChatGPT-to-MyGarmin relationship. MyGarmin validates the assertion as Cloudflare requires for MCP server applications. Installing the Agent Skill does not install or connect a ChatGPT app.

No live ChatGPT/Cloudflare connection has been tested yet. See OpenAI's current [custom MCP connection guide](https://help.openai.com/en/articles/12584461-connecting-custom-mcp-servers-in-chatgpt), [developer setup](https://developers.openai.com/api/docs/guides/custom-mcp-server), and [Cloudflare Managed OAuth](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/managed-oauth/).
