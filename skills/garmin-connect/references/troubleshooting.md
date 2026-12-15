# Troubleshooting

- Authentication failure: use `mygarmin auth status`; if Garmin rejected the key, create a new key and run `mygarmin auth rotate` in a terminal.
- Missing date: check the Garmin calendar date and whether the device synced. No record is not proof that no activity occurred.
- Unsupported query: call `get_capabilities`; this preview implements only its listed subset.
- MCP unavailable: check client command path and run `mygarmin serve --stdio` manually in a private terminal.
- Do not paste error dumps that contain activity or health records into public issues.
