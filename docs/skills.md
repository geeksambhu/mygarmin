# Agent Skill

The skill lives in `skills/mygarmin`. Install it with `npx skills add geeksambhu/mygarmin --skill mygarmin`. This command was tested from a clean temporary project using Vercel's `skills` CLI with telemetry disabled; the CLI found and copied the skill successfully. The project sources at [Agent Skills spec](https://agentskills.io/specification) and [skills.sh docs](https://skills.sh/docs) were reviewed on 2026-12-14.

This adds setup and safe-query instructions to supported agents. It does not install the Rust executable, configure an MCP server, grant Garmin access, or create a ChatGPT app. Direct GitHub installation works before catalog indexing. Skills.sh documents anonymous install telemetry as its leaderboard signal; no synthetic installs or telemetry are generated for this project. The skill is not yet independently confirmed in the skills.sh catalog, so the project makes no listing or popularity claim.
