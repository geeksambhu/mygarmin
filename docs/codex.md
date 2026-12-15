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

MyGarmin also implements Streamable HTTP. It binds to loopback by default and requires a separate origin bearer. The server does not implement end-user OAuth, so don't expose it directly or put its bearer into a committed config. For remote access, use a gateway that authenticates the owner and supplies the origin bearer upstream; the Cloudflare MCP Portal design is documented but not live-tested.

Codex supports authenticated Streamable HTTP servers, including OAuth and bearer tokens, but that client support does not add OAuth to MyGarmin. Configure a remote URL only after its HTTPS gateway and owner policy are verified. For a trusted local setup, use the stdio configuration above.

Official setup reference: [Connect Codex to MCP servers](https://learn.chatgpt.com/docs/extend/mcp?surface=cli).
