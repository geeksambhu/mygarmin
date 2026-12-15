# Dependency review

Reviewed 2026-12-14 against the locked versions in `Cargo.lock`. Packages are obtained only from crates.io through Cargo's checksum-verified registry. No Git dependencies, build-time downloads, external binaries, or JavaScript/Python runtime are used.

## Direct dependencies

| Crate | Locked version | Source and purpose | Review |
|---|---:|---|---|
| `rmcp` | 3.14.0 | [Official MCP Rust SDK](https://github.com/modelcontextprotocol/rust-sdk); protocol server and stdio transport | Apache-2.0; exact pin to the latest official release checked on 2026-12-14. The release commit has a valid GitHub signature; its annotated tag is unsigned. `server`, `macros`, `transport-io`, and `base64` are explicitly enabled. Tool schemas are typed. The published SDK advisories reviewed on 2026-12-14 affect earlier ranges; this version is newer than the stated fixes. Its build script can configure Git hooks only when a workspace `.githooks` directory exists; this repository does not contain one. |
| `tokio` | 1.54.2 | [Tokio](https://github.com/tokio-rs/tokio); async runtime and synchronization | MIT; foundational, actively maintained project. Only runtime features needed by `rmcp` and async HTTP are enabled. |
| `reqwest` | 0.12.28 | [seanmonstar/reqwest](https://github.com/seanmonstar/reqwest); fixed-host Garmin HTTPS client | MIT OR Apache-2.0; rustls TLS only, redirects disabled, bounded response bodies. No native TLS backend. |
| `serde` | 1.0.230 | [serde-rs/serde](https://github.com/serde-rs/serde); typed serialization | MIT OR Apache-2.0; derive feature required for config and API models. |
| `serde_json` | 1.0.157 | [serde-rs/json](https://github.com/serde-rs/json); JSON protocol and Garmin responses | MIT OR Apache-2.0; no arbitrary code execution. |
| `clap` | 4.6.10 | [clap-rs/clap](https://github.com/clap-rs/clap); CLI parsing | MIT OR Apache-2.0; derive macros enabled for maintainable typed commands. |
| `chrono` | 0.4.46 | [chronotope/chrono](https://github.com/chronotope/chrono); dates and durations | MIT OR Apache-2.0; timezone conversion uses `chrono-tz`. |
| `chrono-tz` | 0.10.4 | [chronotope/chrono-tz](https://github.com/chronotope/chrono-tz); IANA timezone database | MIT OR Apache-2.0; required for local date handling and DST. The build script generates the embedded zone table from crate data; it does not fetch network content. |
| `keyring` | 4.2.0 | [open-source-cooperative/keyring-rs](https://github.com/open-source-cooperative/keyring-rs); OS credential store | MIT OR Apache-2.0; only the cross-platform `v1` interface is enabled. Headless Linux can use an external mode-0600 secret file because no desktop secret service is assumed. |
| `secrecy` | 0.10.3 | [iqlusioninc/secrecy](https://github.com/iqlusioninc/crates/tree/main/secrecy); explicit secret exposure and zeroizing drop | Apache-2.0 OR MIT; uses `zeroize`, no custom cryptography. |
| `rpassword` | 7.5.5 | [conradkleinespel/rpassword](https://github.com/conradkleinespel/rpassword); hidden terminal input | Apache-2.0; avoids shelling out to `stty` and restores terminal state safely. |
| `schemars` | 1.2.3 | [GREsau/schemars](https://github.com/GREsau/schemars); JSON Schema derives consumed by `rmcp` | MIT; version 1 matches `rmcp`'s schema API. |
| `thiserror` | 2.0.21 | [dtolnay/thiserror](https://github.com/dtolnay/thiserror); typed application errors | MIT OR Apache-2.0; derive-only error formatting. |
| `axum` | 0.8.9 | [tokio-rs/axum](https://github.com/tokio-rs/axum); loopback Streamable HTTP listener and health routes | MIT; exact pin. Only `http1`, `json`, and `tokio` features are enabled; default features are disabled. Official Tokio project, no package build script. Added for the `rmcp` Tower-compatible HTTP transport. |
| `subtle` | 2.6.1 | [RustCrypto/utils](https://github.com/RustCrypto/utils/tree/master/subtle); constant-time comparison of the origin bearer credential | MIT OR Apache-2.0; already present transitively in the locked graph through cryptographic dependencies; no build script. |
| `tokio-util` | 0.7.20 | [Tokio](https://github.com/tokio-rs/tokio); graceful HTTP shutdown cancellation | MIT; already present transitively in the locked graph; only `rt` is explicitly enabled. |

The dependency graph contains procedural macros from Serde, Clap, Schemars, `thiserror`, and the official RMCP tool macros. They are limited to generating schemas, CLI parsing, error boilerplate, and MCP dispatch; no macro is used to execute external code. The RMCP and timezone build scripts were inspected before compilation. Other transitive packages are locked and checksum-verified; the lockfile and CI checks are part of the supply-chain boundary.

## Security review status

- `cargo tree --workspace --locked -e build` was inspected after adding HTTP transport. There are no build dependencies or package build scripts in the resolved graph. `cargo tree --workspace --locked --edges no-dev` shows the new HTTP graph (`axum`, `axum-core`, `matchit`, `mime`, `httpdate`, `serde_path_to_error`, `sse-stream`, and `tokio-stream`) with crates.io registry sources pinned by `Cargo.lock`; there are no Git or path dependencies.
- RMCP's public security advisory page was reviewed on 2026-12-14. The locked version is outside the disclosed affected ranges reviewed. No RustSec audit has been run for the full graph.
- This source/manifest/lockfile review and successful compilation are not proof that any dependency is free of malicious code or future vulnerabilities. Do not use `cargo update` casually; review lockfile changes, source diffs, advisories, licenses, build scripts, and the resulting graph.
- CI does not install `cargo-audit`, `cargo-deny`, or other executable crates. Dependabot is configured to surface vulnerable Cargo dependencies and GitHub Actions updates. A RustSec audit has not been run; never report one as passed without recording the tool version and output.
- Release CI emits an SPDX 2.3 inventory directly from `Cargo.lock` with the standard Python library and creates GitHub artifact provenance/SBOM attestations using the official, SHA-pinned `actions/attest` action. The SBOM carries registry checksums but leaves third-party license declarations as `NOASSERTION`; verify license data separately before redistribution or license claims.
- No known August 2026 Rust package compromise indicators (`arrayref` 0.3.10, `internment` 0.8.7, `append-only-vec` 0.1.9, or `proc-macro1`) are present in the locked graph reviewed for this build. This is a point-in-time check, not a guarantee against unknown or future malicious releases.
- Never paste an API key into build, test, or diagnostic commands.

## Deliberately excluded

No third-party Garmin wrapper, OAuth framework, database, container base image, or deployment script has been added without a concrete feature and separate review. The systemd unit is native configuration; the Cloudflare Portal remains an externally configured OAuth gateway. MyGarmin does not provide an OAuth server or persistent health storage.
