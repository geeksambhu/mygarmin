# Docker Compose

Build and run MyGarmin with Docker Compose on Linux, macOS, Windows, and 64-bit Raspberry Pi OS. Compose publishes only at host address `127.0.0.1:<MYGARMIN_HOST_PORT>` (default port `18787`). The container opts into its private bridge interface, but every MCP request still requires a valid Cloudflare Access signed assertion and exact owner subject. Do not change the host-side port binding to `0.0.0.0`. The Dockerfile pins official Rust and Debian multi-architecture image digests, builds with the committed Cargo lockfile, and runs as an unprivileged UID. The root filesystem is read-only and Linux capabilities are dropped.

## Configure

1. Install Docker Engine with Compose v2 from the official Docker distribution for your OS.
2. Copy `.env.docker.example` to `.env`. Set `MYGARMIN_UID` and `MYGARMIN_GID` to the owner IDs for host files (`id -u` and `id -g`). Set the canonical HTTPS URL, Cloudflare Access team domain, app AUD tag, and stable owner subject. Keep `.env` private (mode `0600`); do not commit it. `MYGARMIN_HOST_PORT` changes the host's loopback-only port.
3. Run `mygarmin init` on the host with `MYGARMIN_CONFIG=./config.json` and `MYGARMIN_API_KEY_FILE=./secrets/garmin-personal-api.key`. The wizard accepts the Garmin key hidden, records timezone/units and optional training goals, and creates a cache key only when encrypted caching is enabled. Keep config and key file owners aligned with the service UID/GID. The example config disables cache by default.
4. Set the Garmin key file and optional cache key to mode `0600`, owned by the configured UID/GID. Compose mounts them as secrets; credentials are not passed as command arguments or logged. Cloudflare settings remain in the private `.env` file and contain no Garmin credentials.
5. Build and start the service:

```sh
docker compose --env-file .env up -d
```

Compose pulls the published release image by default. To build from the checked-out source instead, use `docker compose --env-file .env up -d --build`.

6. Confirm the listener is available only on host loopback at `127.0.0.1:<MYGARMIN_HOST_PORT>` (default `127.0.0.1:18787`). `/readyz` stays unavailable until config and Garmin key are valid. A Cloudflare Tunnel on the host may route to that address; configure an Access MCP server application with Managed OAuth and an owner-only policy as described in the [Cloudflare guide](cloudflare-tunnel.md).

The release workflow publishes multi-architecture images to `ghcr.io/geeksambhu/mygarmin` after the release binary and SBOM jobs pass. To use the published image, set `MYGARMIN_IMAGE` to the release tag and remove the `build:` section from the service.

The Compose file uses an encrypted local SQLite cache in the host `data` directory when `cache_enabled` is true; the example config defaults it off. The host bind mount keeps ownership aligned with the configured non-root UID/GID. There is no external database or telemetry. Interactive `docker compose run mygarmin init` is not supported because the service container has a read-only root filesystem; use the native CLI for initial setup. Keep a separate backup of the cache key if you back up the encrypted data directory; the health records cannot be recovered without it.
