# Getting started

MyGarmin supports local CLI queries, local MCP over stdio, and an optional loopback Streamable HTTP endpoint for a secured self-hosted remote deployment. Rust 1.100.1 is pinned in `rust-toolchain.toml`; builds use the committed `Cargo.lock`.

From a source checkout:

```sh
cargo install --path crates/mygarmin --locked
mygarmin init
mygarmin doctor
mygarmin today --json
```

Prebuilt platform archives, when available, are published on the [GitHub Releases page](https://github.com/geeksambhu/mygarmin/releases) with SHA-256 checksum files, an SPDX dependency SBOM, and GitHub artifact attestations. Verify the checksum and attestation before installing a downloaded executable.

`mygarmin init` asks for the Garmin API key in a hidden prompt and stores it in the OS credential store. Headless Linux users can use a mode-`0600` secret file through `MYGARMIN_API_KEY_FILE`. See [API key setup](garmin-api-key.md).

Try synthetic data with `mygarmin demo`, or query a synthetic metric without a config or key using `MYGARMIN_DEMO=1 mygarmin metric weight-entries --days 2 --json`. Configure a local MCP client to launch `mygarmin serve --stdio`; see the [Claude](claude.md) and [Codex](codex.md) guides. Remote use requires both a random origin bearer secret and an owner-restricted OAuth gateway; the [Cloudflare guide](cloudflare-tunnel.md) describes the deployment topology. The endpoint is loopback-only, and the live external flow has not yet been verified.

Three pieces are distinct: the Rust executable accesses Garmin, the Agent Skill supplies safe query guidance, and an MCP client launches or connects to the server. A skills.sh install does not install the executable or connect the assistant.
