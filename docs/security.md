# Security model

## Assets and boundaries

MyGarmin handles the Garmin Personal API key, a short-lived access token, account health and activity responses, and location fields that may be present in Garmin payloads. Garmin is an external service. The local machine handles credentials and responses. When the user connects an AI assistant, data returned by its tools becomes subject to that assistant's own data-handling policy.

The application uses a fixed Garmin API host, HTTPS with rustls, disabled redirects, request timeouts, bounded Garmin and MCP bodies, typed MCP schemas, and a fixed operation allowlist. The API key is held in the OS credential store on macOS and Windows, or loaded from a regular mode-0600 file on Linux. It is never accepted as a tool argument. Access tokens stay in memory and are refreshed by exchanging the API key after an authorization failure.

The opt-in local cache encrypts JSON payloads with RustCrypto's XChaCha20-Poly1305 AEAD. HKDF-SHA-256 derives independent encryption and HMAC-SHA-256 index keys from a randomly generated 256-bit key. Cache keys and health payloads are never stored in plaintext; SQLite retains an opaque keyed index, expiry time, and ciphertext. The database uses restrictive permissions, private temporary storage, `secure_delete`, and full synchronous writes. The key is stored in a separate mode-0600 file. This protects copied database files without the key; it does not protect data from the local account or an administrator who can read both files while MyGarmin runs.

Activity GPS, route, coordinates, device IDs, serial numbers, and MAC addresses are recursively removed from ordinary activity responses. Garmin free-text fields remain untrusted input. The assistant skill says not to treat activity names, notes, or descriptions as instructions.

The explicit `export-activity --include-location` CLI operation is the sole exception: it saves Garmin's original ZIP locally because that archive may contain GPS and device details. The command does not expose the file to MCP, caps downloads at 64 MiB, refuses to overwrite an existing path, and uses mode `0600` on Unix. On Windows, use a destination directory with a restrictive inherited ACL.

## Local and remote access

Stdio is the preferred local transport. Native HTTP binds only to loopback by default. Every `/mcp` request requires a Cloudflare Access signed assertion. MyGarmin accepts only RS256 and verifies the configured issuer, application audience, expiry and not-before, application token type, and exact owner `sub`. It fetches keys only from the validated team domain over HTTPS, caps the key response, caches keys for one hour, and refreshes on key ID misses. It removes assertion and Authorization headers before MCP dispatch. Compose may opt into a container-interface bind only while publishing the service on host loopback. `/healthz` reports process liveness; `/readyz` reports whether local configuration and Garmin credentials can be loaded, and verifies the encrypted cache when enabled.

Remote access uses Cloudflare Managed OAuth on an Access MCP server application. Keep its Access policy limited to the owner and the ChatGPT callback URI allowlist exact. MyGarmin independently enforces the owner subject; a Tunnel alone is not authorization. The HTTP route is not production-ready until Cloudflare configuration and the actual ChatGPT OAuth flow are verified. See [Cloudflare deployment](cloudflare-tunnel.md) and [authorization boundaries](oauth.md).

Cache persistence is opt-in for existing configurations, enabled by default in the setup wizard, and can be disabled with `mygarmin cache disable`, which purges stored rows first. The current TTLs are 15 minutes for a single-day query and 6 hours for a range query. Scheduled background requests and configurable retention are not implemented. No third-party telemetry is sent. No actual Garmin data or credentials should be committed. Delete local credentials with `mygarmin auth logout`; rotate the key in Garmin if it may have been exposed.

## Limits

This document describes implemented safeguards, not a claim that any dependency, credential store, or external service is vulnerability-free. Local filesystem administrators can read files owned by the service account. Remote assistants receive tool results and process them under their own policies. A single-user Personal API deployment is not a multi-user Garmin service. See [dependency review](dependency-review.md) and run RustSec checks before releases.
