# Configuration

`mygarmin init` asks for an IANA timezone and `metric` or `imperial` display preference, then creates `~/.config/mygarmin/config.json` with those non-secret preferences. Defaults are `UTC` and `metric`. The raw Garmin measurements are preserved in Garmin's units; the configured preference is reported in each query envelope for the assistant to format. On Unix the file is created atomically with mode `0600`; newly created config directories use mode `0700`. `MYGARMIN_CONFIG` may point to a different preferences file.

On interactive macOS and Windows use `mygarmin auth login`; the Garmin Personal API key is hidden at input and stored in the OS credential store. For headless Linux or containers, set `MYGARMIN_API_KEY_FILE` to a regular file readable by the service account only (mode `0600`). The application rejects symlinks and files accessible to group or other users. Do not put the key in command arguments, chat, logs, or the preferences file.

The configured timezone must be a valid IANA timezone such as `America/Chicago`. `MYGARMIN_TIMEZONE` overrides it for date calculation. `MYGARMIN_DEMO=1` makes MCP calls use synthetic fixtures and makes no Garmin requests; demo results are labelled.

Access tokens are kept in memory, renewed by exchanging the key, and never persisted. MyGarmin does not cache health records in this preview.

## HTTP server (optional)

`mygarmin serve --http` defaults to `127.0.0.1:8787` and refuses non-loopback binds. Set `MYGARMIN_HTTP_BEARER_TOKEN_FILE` to a nonempty mode-`0600` secret file. `MYGARMIN_ALLOWED_HOSTS` is an exact comma-separated list for HTTP Host validation; the default list is localhost only. Requests that include an Origin header are rejected unless its exact value is listed in `MYGARMIN_ALLOWED_ORIGINS`. Wildcards are not accepted. Keep this origin behind a separately authenticated gateway such as the planned Cloudflare MCP Portal setup; see [Cloudflare deployment](cloudflare-tunnel.md).
