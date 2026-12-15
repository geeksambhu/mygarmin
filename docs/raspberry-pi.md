# Raspberry Pi 4 / 5

MyGarmin publishes an `aarch64-unknown-linux-gnu` release binary for 64-bit Linux. The project has been staged for a native systemd deployment on Debian 13 ARM64 and includes a hardened [systemd unit](../deploy/systemd/mygarmin.service). A live Garmin login and Cloudflare Portal connection have not yet been verified.

## Prepare the service

The reviewed [`deploy/prepare-pi.sh`](../deploy/prepare-pi.sh) script installs a verified ARM64 executable and creates the dedicated service account, restrictive directories, placeholder secret files, configuration, and systemd unit. It does not start or enable the service, overwrite existing configuration, or change Cloudflare settings.

1. Obtain an `aarch64-unknown-linux-gnu` executable and its checksum from a verified release or a reproducible local build. Verify the checksum before staging it.
2. Stage the executable, `config.example.json`, `deploy/prepare-pi.sh`, `deploy/mygarmin.env.example`, and `deploy/systemd/mygarmin.service` in one directory tree on the Pi. Keep the staging directory private to your account.
3. From the staged tree, run the installer with the expected 64-character lowercase SHA-256 value:

   ```sh
   sudo ./deploy/prepare-pi.sh ./mygarmin EXPECTED_SHA256
   ```

   It refuses the wrong architecture, a checksum mismatch, symlinks in managed paths, and a different existing systemd unit. Existing configuration is preserved. The starter config uses UTC, metric units, and disables cache persistence; edit `/var/lib/mygarmin/config.json` to set your IANA timezone and units.
4. Set `MYGARMIN_ALLOWED_HOSTS` in `/etc/mygarmin/mygarmin.env` to the exact origin Host header that the Tunnel sends. Keep this file root-owned with group `mygarmin` and mode `0640`. The service listens on loopback port `18787` to avoid colliding with unrelated services.
5. Only after the installer succeeds, enter the Garmin key locally with `sudoedit /etc/mygarmin/secrets/garmin-personal-api.key`. The file is created for `mygarmin` with mode `0600`. Do not paste the key into chat, a command, or a shell history.
6. Create a separate random origin bearer credential with a password manager or cryptographic generator. Enter it into `/etc/mygarmin/secrets/http-origin-token` using `sudoedit`, then configure the same credential as the Cloudflare Portal upstream Bearer value. Never use the Garmin key for this purpose.
7. Configure the dedicated Cloudflare Tunnel and owner-only MCP Portal as described in the [Cloudflare guide](cloudflare-tunnel.md). Route the origin to `http://127.0.0.1:18787`; keep the listener loopback-only. Do not enable Managed OAuth directly on an Access app in front of MyGarmin.
8. Set the desired timezone in the config, verify the origin hostname allowlist, then start the service and check local readiness. Keep it disabled until both secrets and the Cloudflare owner policy are ready. Test direct unauthenticated requests, Portal authorization, and ChatGPT MCP initialization before relying on it.

Never publish the private origin hostname, API key, or origin bearer. Do not install a MyGarmin service by piping a network response into a shell.

The unit runs non-root, has a restrictive umask, uses a read-only system filesystem, and can write only its state directory. It does not enable Docker, change SSH, upgrade unrelated packages, or alter any other service. See [Cloudflare Tunnel](cloudflare-tunnel.md), [security](security.md), and [getting started](getting-started.md).
