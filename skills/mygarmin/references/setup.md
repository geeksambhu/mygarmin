# Setup

Install the instructions with `npx skills add geeksambhu/mygarmin --skill mygarmin`. This installs an Agent Skill only; it does not install the Rust executable or connect an MCP server.

Install `mygarmin` separately from the project README, then run `mygarmin init` in a private terminal. Create a Garmin Personal API key from [Garmin Connect](https://connect.garmin.com/modern/settings/personal-api-key). The prompt hides the key and the CLI checks access before saving. Never put credentials in a chat or MCP argument.

Configure the AI client to launch `mygarmin serve --stdio`. This preview is local-only. Remote ChatGPT HTTP/OAuth is not implemented. See `docs/chatgpt.md` before any remote deployment.
