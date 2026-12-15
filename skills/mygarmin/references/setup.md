# Setup

Install the instructions with `npx skills add geeksambhu/mygarmin --skill mygarmin`. This installs an Agent Skill only; it does not install the Rust executable or connect an MCP server.

Install `mygarmin` separately from the project README, then run `mygarmin init` in a private terminal. In Garmin Connect Web, open **Profile & Account → Settings → Personal API Key** to create a key. The prompt hides the key and the CLI checks access before saving. Never put credentials in a chat or MCP argument.

Configure the AI client to launch `mygarmin serve --stdio` for local use. MyGarmin also offers a loopback-only Streamable HTTP origin protected by a separate bearer secret. Remote access requires a separately configured, owner-restricted OAuth gateway; read the bundled `references/remote.md` before using HTTP. Installing this skill does not configure the executable, tunnel, or OAuth gateway.
