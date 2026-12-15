# ChatGPT connection

This preview does **not** implement remote Streamable HTTP or OAuth. Do not expose it with a tunnel or public reverse proxy. Use local stdio only in clients that support local MCP.

Current OpenAI documentation says remote MCP connections use an HTTPS `/mcp` endpoint. Private health data must be authenticated; ChatGPT expects MCP OAuth 2.1 authorization with PKCE S256, protected resource metadata, issuer/resource/audience checks, short-lived tokens, and an authorization server that supports an eligible client registration method. A home installation must authorize only its owner. The Garmin key authenticates this server to Garmin; a separate OAuth token authorizes ChatGPT to the server. Never forward the Garmin key/token.

See [OpenAI MCP authentication](https://developers.openai.com/apps-sdk/build/auth) and [MCP quickstart](https://developers.openai.com/apps-sdk/quickstart) for the current custom MCP connection flow and client/workspace constraints. ChatGPT availability depends on account, plan, workspace policy, and client surface; follow the connection UI currently available to your account. A skills.sh install does not create a ChatGPT app.

Remote OAuth is a release blocker for internet-facing deployment. No ChatGPT connection has been tested.
