# Codex

Register a local MCP server with command `mygarmin` and arguments `serve`, `--stdio`. Example `~/.codex/config.toml` entry:

```toml
[mcp_servers.garmin]
command = "mygarmin"
args = ["serve", "--stdio"]
```

Use `mygarmin init` from a private terminal first. Never add the Garmin key to TOML or tool arguments. Restart Codex after configuration changes. Supported config keys vary by Codex release; check its current MCP documentation.

Remote Streamable HTTP is not implemented in this preview.
