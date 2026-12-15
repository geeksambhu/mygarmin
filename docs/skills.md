# Agent Skill

The `garmin-connect` Agent Skill is in `skills/garmin-connect`. Install it from the public repository with:

```sh
DISABLE_TELEMETRY=1 npx skills add geeksambhu/mygarmin --skill garmin-connect
```

This installs setup and query guidance for an agent. It does not install the MyGarmin executable, configure an MCP server, grant Garmin access, or create a ChatGPT app. Never send Garmin credentials in chat or load secret files into an assistant.

## Validation and discovery status

- `ruby scripts/validate_skill.rb skills/garmin-connect` validates the frontmatter, name, size, and local references.
- The official `skills` CLI v1.11.0 was checked against the `vercel-labs/skills` source and used with telemetry disabled to install the published skill into a clean temporary Codex project.
- This verifies GitHub repository discovery and installation, not a skills.sh listing or install count.
- No public skills.sh listing is independently verified, and the current CLI documentation offers no separate submission command. No indexing or ranking claim is made.

The Skills CLI collects anonymous skill name, skill files, and timestamp telemetry by default for its catalog. Set `DISABLE_TELEMETRY=1` to opt out. MyGarmin itself sends no telemetry.

For available tools and missing metric handling, see [metrics](metrics.md). For secure setup, see [getting started](getting-started.md).
