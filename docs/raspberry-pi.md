# Raspberry Pi 4 / 5

MyGarmin publishes an ARM64 Linux executable and includes a native systemd deployment for 64-bit Debian. The installer targets `/opt/mygarmin`, creates a dedicated unprivileged account, verifies the binary SHA-256, preserves existing configuration, uses versioned releases with `current` and `previous` symlinks, and leaves the service stopped and disabled. It does not change Cloudflare Tunnel or other services.

## Install

1. Build or download the `aarch64-unknown-linux-gnu` executable and obtain its SHA-256 from a trusted release artifact. Stage the executable and this repository's `config.example.json`, `deploy/prepare-pi.sh`, `deploy/mygarmin.env.example`, and `deploy/systemd/mygarmin.service` in a private directory on the Pi.
2. Run the installer from the staged repository:

   ```sh
   sudo ./deploy/prepare-pi.sh ./mygarmin EXPECTED_SHA256
   ```

   It verifies architecture, executable type, checksum, version string, system account paths, and any existing systemd unit. It never starts or enables the service. It does not install Docker, `cloudflared`, or other server packages.
3. Set the user's IANA timezone and units in `/opt/mygarmin/config/config.json`. Set the canonical public HTTPS origin, Cloudflare Access team domain, application AUD tag, and stable owner subject in `/opt/mygarmin/mygarmin.env` using `sudoedit`. Keep the file root-owned, group `mygarmin`, mode `0640`.
4. Configure Garmin authentication only after MyGarmin is installed. Use a private terminal to edit `/opt/mygarmin/secrets/garmin-personal-api.key`, then set its owner to `mygarmin:mygarmin` and mode to `0600`. Never paste the key into chat, a command argument, Git, or shell history.
5. Configure the existing Cloudflare Tunnel to route the chosen hostname to `http://127.0.0.1:18788`, then configure Cloudflare Access Managed OAuth and the owner-only policy. Follow [Cloudflare Tunnel and OAuth](cloudflare-tunnel.md). Do not change unrelated routes or DNS records.
6. After the key, configuration, and Cloudflare settings are ready, start the service with `sudo systemctl enable --now mygarmin`. Check `systemctl status mygarmin`, `journalctl -u mygarmin`, `/healthz`, `/readyz`, OAuth discovery, and an authenticated ChatGPT MCP request.

The service runs as `mygarmin`, binds only to loopback, has a restrictive umask and filesystem sandbox, can write only its state directory, has a 256 MiB memory cap, and restarts after failure. Logs go to the system journal. The encrypted cache remains opt-in. For rollback, stop MyGarmin, point `/opt/mygarmin/current` to `/opt/mygarmin/previous`, then start it again. Keep a separate backup of the private config and Garmin key; never place backups in the repository.

The project has passed ARM64 binary and synthetic HTTP tests. Production Garmin access, Cloudflare OAuth, and ChatGPT compatibility require private operator setup and are not claimed live until verified. See [security](security.md), [configuration](configuration.md), and [troubleshooting](troubleshooting.md).
