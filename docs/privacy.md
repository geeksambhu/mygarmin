# Privacy

MyGarmin makes Garmin requests only when a user runs an authenticated CLI command or calls a configured MCP tool. It has no telemetry, advertising, or third-party analytics. Health records are not cached in this preview.

Interactive installations save the Garmin key in the OS credential store. Headless installations can supply a mode-`0600` secret file through `MYGARMIN_API_KEY_FILE`; the key is not stored in the JSON preferences file. Garmin access tokens remain in memory. `mygarmin auth logout` deletes the local OS credential and preferences file; a user-managed secret file is deliberately left in place and must be removed by its owner.

Activity responses remove GPS, route, location, and common device-identifier fields. The assistant still receives the remaining Garmin measurements. Those results then follow the connected assistant's privacy and retention policy. Use a narrow query and do not send more data than the question requires.

Use `mygarmin demo` to see synthetic sample data. Do not commit exports, API keys, tokens, account identifiers, activity IDs, health records, or route files.
