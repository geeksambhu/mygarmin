# Security model

## Assets and boundaries

MyGarmin handles the Garmin Personal API key, a short-lived access token, account health and activity responses, and location fields that may be present in Garmin payloads. Garmin is an external service. The local machine handles credentials and responses. When the user connects an AI assistant, data returned by its tools becomes subject to that assistant's own data-handling policy.

The current application is a local, read-only client. It uses a fixed Garmin API host, HTTPS with rustls, disabled redirects, request timeouts, bounded JSON bodies, typed MCP schemas, and a fixed operation allowlist. OAuth credentials are wrapped in `secrecy`; the API key is held in the OS credential store for interactive use or loaded from a restricted file for headless use. It is never accepted as a tool argument.

Activity GPS, route, coordinates, device IDs, serial numbers, and MAC addresses are recursively removed from activity responses. Garmin free-text fields remain untrusted input. The assistant skill says not to treat activity names, notes, or descriptions as instructions.

## Current limits

Only MCP over stdio is implemented. Remote Streamable HTTP, OAuth resource-server authorization, TLS termination, and owner allowlisting are not implemented. Do not expose this process through a public tunnel. Health records are not persisted. No external telemetry is sent. Garmin response data is still unnormalized and may include new vendor fields; review data before sharing.

This document describes implemented safeguards, not a claim that a dependency, credential store, or external service is vulnerability-free. See [dependency review](dependency-review.md) and run RustSec checks before releases.
