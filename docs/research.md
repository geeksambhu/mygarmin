# Research notes

Reviewed 2026-12-15. This is a dated snapshot; official API, protocol, and client requirements can change.

## Primary documentation

- [Garmin Connect Developer Program](https://developer.garmin.com/gc-developer-program/overview/) describes the Personal API as a personal data-access product distinct from the commercial business program.
- [Garmin Personal API FAQ](https://developer.garmin.com/gc-developer-program/personal/personal-faq/) documents one-time API key display, expiry choices, OAuth access token behavior, and key revocation. The official token exchange path and Garmin Swagger operations are recorded in [Garmin API key setup](garmin-api-key.md) and [metric coverage](metrics.md).
- The current Garmin Swagger documents `/usersummary-service/v2/dailysummaries` with inclusive `startDate`/`endDate`, a `data` array of `UserDailySummaryV2DTO`, and nested fields used by local trend calculations. The documented paths include `movement.steps.value`, `movement.steps.distanceInMeters`, `calories.burnedActive`, `heartRate.restingValue`, `stress.avgLevel`, and `intensityMinutes.moderate`/`vigorous`. Garmin's official [Personal API client](https://github.com/garmin/connect-personal-api-python) uses the same date-range operation. MyGarmin preserves the raw response and applies a 90-day local ceiling; it does not assert that a device supplies every field.
- [Garmin Personal Swagger](https://developer.garmin.com/gc-developer-program/personal/swagger-docs/) lists operations for activities, daily summaries, sleep, HRV, steps, stress, Body Battery, heart rate, weight, hydration, fitness age, profile, and wellness activity. Garmin's [official Personal API Python client](https://github.com/garmin/connect-personal-api-python) is also a maintained reference for currently wrapped Personal API operations, including VO2 max, SpO2, food logs, sleep summaries, activity types, and effective weight goals. Its README is Apache-2.0 licensed. MyGarmin uses that project to cross-check documented operation names and paths; no implementation code is copied. An operation in Swagger or a reference client is not evidence that every device/account contains that metric.
- [MCP transport specification](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports) defines stdio and Streamable HTTP. [MCP authorization](https://modelcontextprotocol.io/specification/2025-11-25/basic/authorization) defines protected-resource metadata and OAuth requirements.
- The [official Rust SDK](https://github.com/modelcontextprotocol/rust-sdk) `rmcp` is used for typed stdio and Streamable HTTP protocol handling. MyGarmin pins 3.14.0, released on 2026-12-14; its release commit has a valid GitHub signature, while the annotated release tag is unsigned. It requires Rust 1.88 or newer. The HTTP transport is protected by a private origin bearer and strict host/origin checks; MyGarmin does not implement a user OAuth authorization server.
- [OpenAI remote MCP documentation](https://developers.openai.com/api/docs/mcp) recommends OAuth and describes CIMD/DCR registration for server implementations. The [OpenAI authentication guide](https://developers.openai.com/plugins/build/auth) requires protected-resource and authorization metadata, PKCE, resource echo, and token validation for a direct OAuth resource server.
- [Cloudflare MCP Portals](https://developers.cloudflare.com/cloudflare-one/access-controls/ai-controls/mcp-portals/) provide a separate Managed OAuth layer for MCP clients and can reach private upstream MCP servers through Gateway when a private hostname or CIDR route is configured. [Cloudflare Managed OAuth](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/managed-oauth/) supports non-browser OAuth clients. Design decision: keep Garmin credentials local and use the Portal as the remote OAuth gateway, while requiring an independent origin bearer credential for a public upstream. This depends on an owner-only Access identity policy and has not been exercised with a live Portal/ChatGPT account.
- [Agent Skills specification](https://agentskills.io/specification) defines the `SKILL.md` format. [skills.sh docs](https://skills.sh/docs) describe discovery and installation; an installable GitHub skill does not install a Rust executable or connect a remote MCP server.

## Existing alternatives

| Alternative | Approach | Opportunity for MyGarmin |
|---|---|---|
| [JonasLaux/garmin-skill](https://github.com/JonasLaux/garmin-skill) | Agent Skill and helper tooling centered on Garmin Personal API | Provide a native Rust executable, formal MCP server, and explicit API-key boundary. |
| [dsebastien/ai-skill-garmin](https://github.com/dsebastien/ai-skill-garmin) | MIT Agent Skill with a Bun helper using Garmin Connect mobile login and email/password/MFA configuration; includes sleep, HRV, readiness, activity, and weekly commands | Keep to Garmin's documented Personal API key exchange; do not collect passwords/MFA or rely on mobile authentication behavior. |
| [Canifi Life OS Garmin Connect skill](https://skills.sh/andrejones92/canifi-life-os/garmin-connect) | Skill published through skills.sh and integrated with a larger workflow | Keep setup standalone and avoid coupling to another assistant or life-management product. |
| [barcia/mygarmin](https://github.com/barcia/mygarmin) | Self-hosted remote MCP with OAuth-oriented deployment | Preserve owner-only authorization and verify every OAuth and tunnel layer before enabling remote service. |
| [tamcore/mygarmin](https://github.com/tamcore/mygarmin) | Multi-transport Go implementation | Avoid undocumented Connect endpoints and account-password/session authentication; use Garmin's documented Personal API only. |
| [Garmin Connect Personal API Python client](https://github.com/garmin/connect-personal-api-python) | Official Apache-2.0 Python client/CLI with key-file and environment setup, direct endpoint commands, and maintained endpoint wrappers | Rust distribution, MCP tool schemas and assistant workflow guidance; use its operation map as a cross-check, not copied code. |

Competitor review is not a security audit of those repositories. No external code is copied into this project. A clean temporary install of alpha7 succeeded with the reviewed `skills` CLI v1.11.0. A separate genuine telemetry-enabled clean install also succeeded, but `skills find mygarmin --owner geeksambhu` still returns no listing. The skills.sh docs state that listings are based on anonymous CLI install telemetry and provide no separate submission form; directory listing remains unverified.

## Design decisions

1. Authenticate to Garmin only through the documented Personal API key exchange. Never collect Garmin passwords, MFA codes, cookies, or browser sessions.
2. Use the official `rmcp` SDK for local stdio and Streamable HTTP. Bind HTTP to loopback, require an origin bearer, and enforce exact Host/Origin allowlists. Remote use remains gated by owner-only Portal policy and live compatibility verification.
3. Keep a fixed Garmin host and fixed documented endpoint paths; callers cannot choose arbitrary URLs. Disable redirects and cap response bodies. Locally cap multi-day requests at 90 days where the API reference does not establish a smaller limit, without describing that local guard as a Garmin rate or range limit.
4. Retry an expired access token once. Retry idempotent GETs for 429 and selected 5xx responses at most twice, honor a bounded `Retry-After`, use short exponential delay with jitter when Garmin omits a usable header, and cap in-flight Garmin operations per client.
5. Retain Garmin's response fields for currently implemented operations, while adding explicit retrieval metadata and removing location/device-identifying fields from activity results.
6. Offer opt-in encrypted local caching with an independent key file, restrictive permissions, bounded response size, expiration, and purge/disable commands. Existing configs remain non-persistent until the user opts in; the setup wizard defaults to the encrypted cache.
7. State unsupported Garmin metrics explicitly. Do not calculate unofficial Garmin scores or infer missing measurements.

## Supply-chain research

The direct dependencies and code-generation/build-script review are in [dependency review](dependency-review.md). No Git dependency, arbitrary package installer, or runtime downloaded binary is used. The official RMCP source was inspected because its package build script can configure hooks in a workspace with `.githooks`; this repository contains no such directory. The `Cargo.lock` is committed and dependency changes require review.

## Gaps to close before production use

- Verify a live Cloudflare Portal owner policy, tunnel route, and ChatGPT OAuth connection before claiming remote deployment support.
- Extend Garmin mock-server coverage for expiry/retry and remaining endpoint mappings; current tests cover key exchange and the implemented metric paths.
- Expand capability coverage further from the current official Swagger and Garmin's maintained Personal API reference, with account/device availability distinguished from unsupported operations.
- Complete live Garmin verification privately and ChatGPT client compatibility testing before claiming those integrations work.
