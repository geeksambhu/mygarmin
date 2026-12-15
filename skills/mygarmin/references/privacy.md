# Privacy

Interactive installs store the Garmin Personal API key in the OS credential store. Headless Linux can use a regular mode-`0600` file via `MYGARMIN_API_KEY_FILE`; the preferences JSON never stores the key. Existing installations do not cache health records until enabled. When enabled, query responses are encrypted locally with a separate mode-`0600` cache key; cache hits report retrieval time and unknown Garmin sync freshness. Run `mygarmin cache status`, `mygarmin cache purge`, or `mygarmin cache disable` to inspect, delete, or disable persistence. Do not read secret files into assistant context.

Activity responses remove recognized location, route, and device-identifier fields, but review data before sharing because Garmin can change its response schema. The connected assistant receives tool results and applies its own data-handling policy.
