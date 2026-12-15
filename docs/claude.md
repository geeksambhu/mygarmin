# Claude

## Claude Desktop: local server

Use stdio for a local installation. Run `mygarmin init` in a terminal first; the Garmin key is entered there and stays outside assistant configuration. Claude Desktop currently promotes Desktop Extensions for local servers; MyGarmin does not yet ship a `.mcpb` extension. For a manual JSON configuration, add this entry to Claude Desktop’s local MCP configuration. Use an absolute path to the executable because desktop apps may not inherit your shell `PATH`:

```json
{
  "mcpServers": {
    "mygarmin": {
      "command": "/absolute/path/to/mygarmin",
      "args": ["serve", "--stdio"]
    }
  }
}
```

Save the configuration and restart Claude Desktop. Check connection status under the local MCP servers section of Extensions; older layouts expose it in Settings → Developer. Local stdio servers use your computer's network and credentials. They are separate from Claude's account-managed remote connectors.

## Claude Code: local server

Run:

```sh
claude mcp add --transport stdio mygarmin -- mygarmin serve --stdio
claude mcp get mygarmin
```

If `mygarmin` is not on `PATH`, replace it with the executable's absolute path. Claude Code documents `claude mcp add --transport stdio <name> -- <command> [args...]`; run `/mcp` in a Claude Code session to inspect the connection.

## Remote MCP

MyGarmin implements Streamable HTTP, but its listener binds to loopback by default, authenticates with a separate origin bearer, and does not implement end-user OAuth. Do not put that bearer in a Claude command, project file, or chat. A remote setup needs a public HTTPS endpoint and a gateway that enforces owner sign-in and supplies the origin bearer upstream; the documented Cloudflare MCP Portal design has not been live-tested.

Claude custom remote connectors are available on Free, Pro, Max, Ultra, Team, and Enterprise plans. Free accounts are limited to one custom connector. Team and Enterprise organizations require an Owner or Primary Owner to add the connector. Anthropic's cloud connects to the remote endpoint, which must be reachable over HTTPS on port 443. Once a compatible owner-authenticated endpoint is ready, Claude Code can add it with `claude mcp add --transport http mygarmin <remote-HTTPS-MCP-URL>`; Claude Desktop users add it through the account's custom connectors flow. Confirm the current plan and workspace controls in Claude before relying on a remote connector.

Official setup references: [Claude Code MCP guide](https://code.claude.com/docs/en/mcp), [Claude Desktop local MCP servers and extensions](https://support.claude.com/en/articles/10949351-getting-started-with-local-mcp-servers-on-claude-desktop), and [remote MCP connectors](https://support.claude.com/en/articles/11175166-get-started-with-custom-connectors-using-remote-mcp).
