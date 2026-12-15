# Security model

## Assets and boundaries

MyGarmin handles the Garmin Personal API key, a short-lived access token, account health and activity responses, and location fields that may be present in Garmin payloads. Garmin is an external service. The local machine handles credentials and responses. When the user connects an AI assistant, data returned by its tools becomes subject to that assistant's own data-handling policy.

The application uses a fixed Garmin API host, HTTPS with rustls, disabled redirects, request timeouts, bounded Garmin and MCP bodies, typed MCP schemas, and a fixed operation allowlist. The API key is held in the OS credential store for interactive use or loaded from a regular, mode-0600 secret file for headless use. It is never accepted as a tool argument. Access tokens stay in memory and are refreshed by exchanging the API key after an authorization failure.

Activity GPS, route, coordinates, device IDs, serial numbers, and MAC addresses are recursively removed from ordinary activity responses. Garmin free-text fields remain untrusted input. The assistant skill says not to treat activity names, notes, or descriptions as instructions.

## Local and remote access

Stdio is the preferred local transport. The optional HTTP transport binds only to loopback, requires a separate mode-0600 bearer secret, uses constant-time credential comparison, strips the origin Authorization header before invoking MCP, and applies exact host/origin allowlists. `/healthz` reports process liveness; `/readyz` reports whether local configuration and Garmin credentials can be loaded. The HTTP origin is not directly suitable for internet exposure.

For remote access, Cloudflare MCP Portal is intended to provide the assistant's OAuth login and owner identity policy. A separate random origin bearer credential authenticates Portal-to-Pi traffic. The Garmin key/token is never passed to the Portal. This topology is not yet verified against a live Cloudflare Portal or ChatGPT account. See [Cloudflare deployment](cloudflare-tunnel.md) and [authorization boundaries](oauth.md).

No health-data cache, third-party telemetry, or background requests are currently implemented. No actual Garmin data or credentials should be committed. Delete local credentials with `mygarmin auth logout`; rotate the key in Garmin if it may have been exposed.

## Limits

This document describes implemented safeguards, not a claim that any dependency, credential store, or external service is vulnerability-free. Local filesystem administrators can read files owned by the service account. Remote assistants receive tool results and process them under their own policies. A single-user Personal API deployment is not a multi-user Garmin service. See [dependency review](dependency-review.md) and run RustSec checks before releases.
