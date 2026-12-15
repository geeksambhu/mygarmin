# Getting started

MyGarmin supports local CLI queries and MCP over stdio. Rust 1.100.1 is pinned in `rust-toolchain.toml`; Cargo builds are locked with `Cargo.lock`.

From a source checkout:

```sh
cargo install --path crates/mygarmin --locked
mygarmin init
mygarmin doctor
mygarmin today --json
```

Prebuilt platform archives, when available, are published on the [GitHub Releases page](https://github.com/geeksambhu/mygarmin/releases) with SHA-256 checksum files. Verify the checksum before installing a downloaded executable.

`mygarmin init` asks for the Garmin API key in a hidden prompt and stores it in the OS credential store. Headless Linux users may instead use a mode-`0600` secret file through `MYGARMIN_API_KEY_FILE`. See [API key setup](garmin-api-key.md).

Try synthetic data with `mygarmin demo`. Configure an MCP client to launch `mygarmin serve --stdio`; see the [Claude](claude.md) and [Codex](codex.md) guides. `mygarmin serve --http` is disabled because owner-only OAuth is not implemented.

Three pieces are distinct: the Rust executable performs Garmin requests, the Agent Skill supplies safe query guidance, and an MCP client launches or connects to the server.
