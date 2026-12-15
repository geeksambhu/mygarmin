# Codex

## Local stdio server

Install the executable and run `mygarmin init` in a private terminal. Add the server with the Codex CLI:

```sh
codex mcp add mygarmin -- mygarmin serve --stdio
codex mcp list
```

Or add this entry to `~/.codex/config.toml`:

```toml
[mcp_servers.mygarmin]
command = "mygarmin"
args = ["serve", "--stdio"]
```

Use the executable's absolute path if it is not available through Codex's `PATH`. Keep Garmin keys out of TOML, environment blocks, and MCP arguments. The ChatGPT desktop app, Codex CLI, and IDE extension share this Codex configuration; ChatGPT web does not read local Codex configuration.

## Streamable HTTP

MyGarmin also implements Streamable HTTP. It binds to loopback by default and requires Cloudflare Access Managed OAuth with a signed owner assertion validated by the origin. For remote access, use the documented Cloudflare Tunnel and owner-only Access setup; it is not live-tested yet.

Codex supports authenticated Streamable HTTP servers, including OAuth. Configure a remote URL only after its HTTPS endpoint, Access identity policy, and assertion validation are verified. For a local setup, use stdio above.

Official setup reference: [Connect Codex to MCP servers](https://learn.chatgpt.com/docs/extend/mcp?surface=cli).
