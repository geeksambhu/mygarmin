# Privacy

Interactive installs store the Garmin Personal API key in the OS credential store. Headless Linux can use a regular mode-`0600` file via `MYGARMIN_API_KEY_FILE`; the preferences JSON never stores the key. Health records are not cached.

Activity responses remove recognized location, route, and device-identifier fields, but review data before sharing because Garmin can change its response schema. The connected assistant receives tool results and applies its own data-handling policy.
