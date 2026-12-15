# Remote authorization

MyGarmin remote MCP requests use Cloudflare Access Managed OAuth. The trust relationships are separate:

1. MyGarmin authenticates to Garmin with the user's Personal API key.
2. ChatGPT obtains a short-lived OAuth token from Cloudflare Access.
3. Cloudflare Access validates its token and forwards a signed `Cf-Access-Jwt-Assertion` to MyGarmin.
4. MyGarmin verifies signature, exact configured issuer, Access application audience, expiry, not-before, application token type, and the configured owner `sub` before any MCP request is processed.

The server exposes protected-resource metadata at `/.well-known/oauth-protected-resource`; unauthenticated MCP requests receive a `WWW-Authenticate` challenge pointing to that metadata. Cloudflare Managed OAuth provides authorization-server metadata and the authorization-code flow. Use its exact current ChatGPT redirect URI allowlist. Do not add wildcard redirects.

The owner subject is a private stable identity value configured as `MYGARMIN_ACCESS_OWNER_SUBJECT`. Configure a Cloudflare Access allow policy for the same owner. Both Cloudflare policy and origin-side `sub` validation must pass. App-wide authorization is read-only: all MyGarmin MCP tools read Garmin data.

MyGarmin downloads public signing keys only from the fixed Cloudflare team-domain certificate endpoint over HTTPS. It rejects non-RS256 algorithms, missing claims, incorrect issuers or audiences, expired/not-yet-valid tokens, wrong token types, and non-owner subjects. It does not log assertions and strips both Cloudflare and Authorization credentials before MCP dispatch.

This deployment uses Cloudflare Managed OAuth as the authorization service; MyGarmin does not run its own general-purpose OAuth server. The Raspberry Pi configuration requires `MYGARMIN_PUBLIC_URL`, `MYGARMIN_ACCESS_TEAM_DOMAIN`, `MYGARMIN_ACCESS_AUD`, and `MYGARMIN_ACCESS_OWNER_SUBJECT`. All values stay in a private server-side environment file.

See [Cloudflare deployment](cloudflare-tunnel.md), [security model](security.md), and [privacy notes](privacy.md).

References: [MCP authorization](https://modelcontextprotocol.io/specification/2025-11-25/basic/authorization), [OpenAI MCP authentication](https://developers.openai.com/plugins/build/auth), [Cloudflare Managed OAuth](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/managed-oauth/), [Cloudflare JWT validation](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/validating-json/).
