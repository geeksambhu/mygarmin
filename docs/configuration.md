# Configuration

`mygarmin init` asks for an IANA timezone and `metric` or `imperial` display preference, then creates `~/.config/mygarmin/config.json` with those non-secret preferences. Defaults are `UTC` and `metric`. The raw Garmin measurements are preserved in Garmin's units; the configured preference is reported in each query envelope for the assistant to format. On Unix the file is created atomically with mode `0600`; newly created config directories use mode `0700`. `MYGARMIN_CONFIG` may point to a different preferences file.

On interactive macOS and Windows use `mygarmin auth login`; the Garmin Personal API key is hidden at input and stored in the OS credential store. For headless Linux or containers, set `MYGARMIN_API_KEY_FILE` to a regular file readable by the service account only (mode `0600`). The application rejects symlinks and files accessible to group or other users. Do not put the key in command arguments, chat, logs, or the preferences file.

The configured timezone must be a valid IANA timezone such as `America/Chicago`. `MYGARMIN_TIMEZONE` overrides it for date calculation. `MYGARMIN_DEMO=1` makes MCP calls use synthetic fixtures and makes no Garmin requests; demo results are labelled.

Access tokens are kept in memory, renewed by exchanging the key, and never persisted. MyGarmin does not cache health records in this preview.
