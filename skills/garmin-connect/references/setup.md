# Setup

Install the instructions with `DISABLE_TELEMETRY=1 npx skills add geeksambhu/mygarmin --skill garmin-connect`. This installs an Agent Skill only; it does not install the Rust executable or connect an MCP server.

Install `mygarmin` separately from the project README, then run `mygarmin init` in a private terminal. In Garmin Connect Web, open **Profile & Account → Settings → Personal API Key** to create a key. The prompt hides the key and the CLI checks access before saving. Never put credentials in a chat or MCP argument.

Configure the AI client to launch `mygarmin serve --stdio` for local use. The optional Streamable HTTP server binds to loopback by default. Remote access requires a separately configured Cloudflare Access Managed OAuth application, owner-only policy, and validated Access assertions; read `references/remote.md` before using HTTP. Installing this skill does not install the executable or configure the server, tunnel, or OAuth.
