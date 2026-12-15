# Changelog

## 0.1.0-alpha.11 - 2026-12-15

- Replace static remote bearer authentication with Cloudflare Access Managed OAuth and strict signed owner assertion validation.
- Add bounded Cloudflare JWKS retrieval, rotation handling, audience/issuer/time checks, and synthetic auth coverage.
- Isolate Linux Garmin key files from desktop keyring dependencies and harden versioned Raspberry Pi installation.
- Publish the Agent Skill as `garmin-connect` and verify clean CLI installation instructions.
- Update Cloudflare, ChatGPT, privacy, and deployment documentation for the direct Access OAuth flow.
- Live Garmin, Cloudflare OAuth, and ChatGPT sign-in remain unverified; see [deployment limitations](docs/cloudflare-tunnel.md).

## 0.1.0-alpha.10 - 2026-12-15

- Add a compact adjacent-week MCP report over seven documented Garmin daily fields, preserving sample counts and missing-data warnings.
- Include the weekly report in `get_capabilities`; validate its date range with checked calendar arithmetic.
- Require private configuration-file permissions and document the Pi deployment preferences file.
- Clarify the Cloudflare Portal OAuth/origin-bearer split and the supported loopback Tunnel layout.
- Add a local-only Garmin activity ZIP export with a required precise-location opt-in, a 64 MiB cap, and private no-overwrite file creation.
- Add a checksum-verified Pi preparation script and a dedicated Cloudflare Tunnel unit that preserves the existing connector service.
- Add Garmin's separate individual weight-entry operation (`weight_entries`) for bounded history queries.
- Expose Garmin's single-date user summary as `user_summary`, separate from the V2 daily-summary response.
- Allow supported read-only metric CLI queries to run against clearly labelled synthetic fixtures with `MYGARMIN_DEMO=1`, without loading credentials or configuration.
- Add a separate Garmin single-date user summary and individual weight-entry history operation.
- Add a lockfile source and known-malicious-release guard before CI and release builds; do not add Rust dependencies.
- Require exact Host allowlists and explicit opt-in for container bridge binds while Compose remains host-loopback-only.
- Add stdio, protected Streamable HTTP, Docker, and Agent Skill validation to CI.
- Pin Dockerfile frontend and document current skills CLI/catalog verification results.
- Live Garmin, ChatGPT and Cloudflare Portal authorization remain unverified; this release requires owner setup for remote access.

## 0.1.0-alpha.9

- Add opt-in encrypted local SQLite caching with private files, independent keys, bounded payloads, expiry, status, purge, and disable controls.
- Preserve no-persistence defaults for existing configurations; the first-run wizard asks before enabling the cache.
- Report cache hits and retrieval time without claiming Garmin source synchronization freshness.
- Review newly direct dependencies and SQLite build behavior; no RustSec full-graph audit tool is installed or claimed.
- Live Garmin, Cloudflare Portal, and ChatGPT remain unverified until owner setup.

## 0.1.0-alpha.8

- Add an inclusive daily summary range query for up to 90 days to the MCP server and CLI.
- Add deterministic local trends for seven fields in Garmin's documented V2 daily summary schema, including sample size, coverage, missing dates, and comparison between the first and second halves of the range.
- Keep trend calculations explicit about source fields, units, and missing-data behavior; do not recreate Garmin scores or impute zeros.
- Add credential-free synthetic trend demos and tests. Live Garmin, Cloudflare Portal, and ChatGPT remain unverified.

## 0.1.0-alpha.7

- Add bounded activity pagination and optional activity type/subtype filters to the CLI and MCP tool.
- Return pagination metadata and validate filter characters before building the fixed Garmin query.
- Keep dependency set unchanged; live Garmin behavior remains unverified until a key is configured.

## 0.1.0-alpha.6

- Add documented read operations for VO2 max history, SpO2 acclimation, sleep summaries, wellness activity summaries, effective weight goals, nutrition logs, and activity type reference data.
- Add a dedicated cycle-health tool with an explicit-use instruction for highly sensitive menstrual data.
- Retry Garmin read requests on bounded 429/selected 5xx responses with Retry-After support and jittered backoff; cap concurrent requests per client.
- Extract the Garmin API client into a first-party workspace library, leaving CLI/MCP transport orchestration in the executable crate.
- Expand the MCP metric allowlist and synthetic demo markers; keep added history queries locally bounded to 90 days.
- Cross-check the API map against Garmin's maintained Personal API client without copying its implementation.
- Keep release prerelease pending live Garmin, Cloudflare Portal, and ChatGPT verification.

## 0.1.0-alpha.5

- Update CLI and installation guidance to Garmin's current documented Personal API key navigation.
- Keep the release prerelease while live Garmin, Cloudflare Portal, and ChatGPT connections await owner setup.

## 0.1.0-alpha.4

- Add digest-pinned, non-root Linux container build and hardened Docker Compose deployment for x86_64 and ARM64.
- Publish multi-architecture GHCR images on release with BuildKit provenance and SBOM metadata.
- Fix release SBOM attestation by associating the SBOM with the Linux release archive.
- Validate the container build and synthetic demo locally; live Garmin, Cloudflare Portal, and ChatGPT remain unverified.

## 0.1.0-alpha.3

- Generate a locked-dependency SPDX 2.3 SBOM with release assets and checksums.
- Attest each platform archive's provenance and the SBOM with GitHub artifact attestations.
- Use the Pi deployment port configured for the target host without changing unrelated listeners.
- Keep Cloudflare DNS/tunnel and live Garmin/ChatGPT verification explicit; no credentials or health records are included.

## 0.1.0-alpha.2

- Add authenticated loopback Streamable HTTP transport using the official RMCP server transport.
- Require a separate mode-0600 origin bearer secret; validate hosts and browser origins and reject non-loopback binds.
- Add MCP HTTP initialize, tool-list, authorization, host, and origin tests.
- Document the planned Cloudflare MCP Portal OAuth boundary and native Raspberry Pi systemd setup.
- Keep live Garmin, Cloudflare Portal, and ChatGPT integrations explicitly marked unverified.

## 0.1.0-alpha.1

- Local CLI and official RMCP stdio server with read-only Garmin Personal API authentication.
- Read operations for daily summaries, sleep, activities/details/workout segments, steps, stress, hydration, HRV, Body Battery, daily heart rate, configured zones, weight summaries, and fitness age.
- Synthetic demo responses, strict metric allowlists, endpoint range limits, credential protection, and explicit unsupported capability reporting.
- Remote Streamable HTTP/OAuth, ChatGPT connection, container deployment, Pi/Cloudflare deployment, encrypted persistent storage, background sync, and advanced analytics remain unimplemented.
