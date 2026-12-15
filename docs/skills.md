# Agent Skill

The skill lives in `skills/mygarmin`. Install it with `npx skills add geeksambhu/mygarmin --skill mygarmin`. A clean temporary install was tested with Vercel's `skills` CLI v1.11.0; it found and copied the alpha7 skill. A second genuine clean install enabled the CLI's anonymous telemetry to request catalog indexing. The [Agent Skills spec](https://agentskills.io/specification) and [skills.sh docs](https://skills.sh/docs) were reviewed on 2026-12-15.

This adds setup and safe-query instructions to supported agents. It does not install the Rust executable, configure an MCP server, grant Garmin access, or create a ChatGPT app. Direct GitHub installation works before catalog indexing. Skills.sh says its directory uses anonymous CLI install telemetry and has no separate submission form. `skills find mygarmin --owner geeksambhu` still returns no result after the genuine install, so the catalog listing remains unverified and no popularity claim is made.
