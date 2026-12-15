# Remote OAuth status

Remote Streamable HTTP and OAuth are **not implemented** in this preview. The executable supports MCP over local stdio only. Do not expose it through a reverse proxy, Cloudflare Tunnel, or public listener.

A future remote server must keep these relationships separate:

1. MyGarmin authenticates to Garmin with the user's Personal API key and exchanges it for a short-lived Garmin access token.
2. ChatGPT or another MCP client authenticates to MyGarmin through an OAuth authorization flow that grants access to the configured owner installation.

The remote implementation must follow the current MCP authorization specification, including protected-resource metadata, authorization code with PKCE S256, resource and audience validation, exact redirect URIs, short-lived access tokens, revocation, explicit owner consent, and strict host/origin validation. It must never pass Garmin credentials to the MCP client or use an unauthenticated fallback.

No OAuth provider, client registration, owner allowlist, discovery endpoint, or token validation is configured here. See [ChatGPT connection status](chatgpt.md) and the [security model](security.md).
