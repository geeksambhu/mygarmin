# Raspberry Pi 4 / 5

MyGarmin publishes an `aarch64-unknown-linux-gnu` release binary for 64-bit Linux. The project has been staged for a native systemd deployment on Debian 13 ARM64 and includes a hardened [systemd unit](../deploy/systemd/mygarmin.service). A live Garmin login and Cloudflare Portal connection have not yet been verified.

## Install the service

1. Download the Linux ARM64 archive and checksum from the [latest release](https://github.com/geeksambhu/mygarmin/releases). Verify the checksum before extraction.
2. Create a dedicated `mygarmin` service account with no login shell. Install the binary to `/usr/local/bin/mygarmin` and make it owned by root, mode `0755`.
3. Create `/var/lib/mygarmin` owned by `mygarmin:mygarmin`, mode `0700`.
4. Create `/etc/mygarmin/secrets` owned by `root:mygarmin`, mode `0750`. Create empty placeholder files named `garmin-personal-api.key` and `http-origin-token`, owner `mygarmin:mygarmin`, mode `0600`. The key is not yet valid; readiness stays false until you add your key and valid preferences.
5. Copy `deploy/mygarmin.env.example` to `/etc/mygarmin/mygarmin.env`, set the exact tunnel origin hostname in `MYGARMIN_ALLOWED_HOSTS`, then set owner root/group mygarmin and mode `0640`. The supplied unit uses port `18787` to avoid colliding with existing services on the target Pi. Do not commit this file or its hostname.
6. Copy `deploy/systemd/mygarmin.service` to `/etc/systemd/system/mygarmin.service`; run `systemctl daemon-reload`. Keep the service disabled until after the owner has supplied the API key and the origin bearer is configured.
7. Install a dedicated Cloudflare Tunnel for the service; follow the [Cloudflare deployment guide](cloudflare-tunnel.md). Route its private origin hostname to `http://127.0.0.1:18787`, and keep the MyGarmin process bound to loopback.
8. Add the Garmin key locally to `/etc/mygarmin/secrets/garmin-personal-api.key` only when requested for the live authentication check. Do not send it in chat or run commands that include the key. The file must remain owned by `mygarmin:mygarmin`, mode `0600`.
9. Generate a random origin bearer credential using a local password manager or cryptographic generator. Put the same value in the protected Pi file `/etc/mygarmin/secrets/http-origin-token` and Cloudflare Portal's upstream Bearer credential field. Never put it in a URL or repository.
10. Start the service and verify local readiness; then validate the tunneled origin and Portal owner policy before adding the Portal `/mcp` endpoint to ChatGPT.

Never publish the private origin hostname, API key, or origin bearer. Do not install a MyGarmin service by piping a network response into a shell.

The unit runs non-root, has a restrictive umask, uses a read-only system filesystem, and can write only its state directory. It does not enable Docker, change SSH, upgrade unrelated packages, or alter any other service. See [Cloudflare Tunnel](cloudflare-tunnel.md), [security](security.md), and [getting started](getting-started.md).
