# Privacy

MyGarmin makes Garmin requests only when a user runs an authenticated CLI command or calls a configured MCP tool. It has no telemetry, advertising, or third-party analytics. Existing configurations do not persist health records until caching is enabled; the setup wizard asks and defaults to encrypted caching. Use `mygarmin cache status`, `mygarmin cache purge`, or `mygarmin cache disable` to inspect counts, remove cached records, or turn persistence off. See [configuration](configuration.md) for key and database locations, cache expiration, and limitations.

Interactive installations save the Garmin key in the OS credential store. Headless installations can supply a mode-`0600` secret file through `MYGARMIN_API_KEY_FILE`; the key is not stored in the JSON preferences file. Garmin access tokens remain in memory. `mygarmin auth logout` deletes the local OS credential and preferences file; a user-managed secret file is deliberately left in place and must be removed by its owner.

Activity responses remove GPS, route, location, and common device-identifier fields. The assistant still receives the remaining Garmin measurements. Those results then follow the connected assistant's privacy and retention policy. Use a narrow query and do not send more data than the question requires.

Use `mygarmin demo` to see synthetic sample data. Do not commit exports, API keys, tokens, account identifiers, activity IDs, health records, or route files.
