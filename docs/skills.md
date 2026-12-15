# Agent Skill

The `mygarmin` Agent Skill is in `skills/mygarmin`. Install it from the public repository with:

```sh
npx skills add geeksambhu/mygarmin --skill mygarmin
```

This installs setup and query guidance for an agent. It does not install the MyGarmin executable, configure an MCP server, grant Garmin access, or create a ChatGPT app. Never send Garmin credentials in chat or load secret files into an assistant.

## Validation and discovery status

- `ruby scripts/validate_skill.rb skills/mygarmin` validates the frontmatter, name, size, and local references.
- The official `skills` CLI package was reviewed and audited in an isolated temporary directory. Its programmatic install API copied the local skill into a clean temporary universal-agent directory; the installed seven files matched the source and passed validation.
- The CLI command itself could not be verified in this host environment because its run aborted with a missing Homebrew `libsimdutf` library. No installed skill files resulted from that CLI run.
- The skills.sh search API returned no result for `mygarmin` under `geeksambhu` on 2026-12-15. A public listing and install count are not verified. No indexing claim is made.

The skills CLI can use anonymous install telemetry for its catalog. Keep `DO_NOT_TRACK=1` or pass `--no-telemetry` when privacy is preferred. MyGarmin itself sends no telemetry.

For available tools and missing metric handling, see [metrics](metrics.md). For secure setup, see [getting started](getting-started.md).
