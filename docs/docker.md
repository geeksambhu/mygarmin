# Docker Compose (Linux)

Build and run the same loopback-only HTTP MCP server using Docker Compose on Linux and Raspberry Pi OS 64-bit. `compose.yaml` uses host networking so the process can bind to `127.0.0.1`; Docker Desktop host networking varies by version and is not covered here. The Dockerfile pins official Rust and Debian multi-architecture image digests, builds with the committed Cargo lockfile, and runs the binary as an unprivileged UID. The root filesystem is read-only, capabilities are dropped, and no ports are published on all interfaces.

## Configure

1. Install Docker Engine with Compose v2 from the official Docker distribution for your OS.
2. Copy `.env.docker.example` to `.env`. Set `MYGARMIN_UID` and `MYGARMIN_GID` to the owner IDs for the host files (`id -u` and `id -g`), and set an exact `MYGARMIN_ALLOWED_HOSTS` value for the Cloudflare Tunnel origin hostname if using a tunnel.
3. Copy `config.example.json` to `config.json`, then set the user's IANA timezone and units. This file contains preferences only.
4. Create a `secrets` directory with mode `0700`. Place the Garmin Personal API key in `secrets/garmin-personal-api.key` and the independent random origin bearer in `secrets/http-origin-token`. Set both files to mode `0600`, owned by the UID/GID configured in `.env`. These are mounted as Compose secrets and are never passed as environment values or command arguments.
5. Build and start the service:

```sh
docker compose --env-file .env up -d
```

Compose pulls the published release image by default. To build from the checked-out source instead, use `docker compose --env-file .env up -d --build`.

6. Confirm the origin listener is available only on loopback at `127.0.0.1:18787`. `/readyz` returns unavailable until the config and Garmin key are valid. A configured Cloudflare Tunnel can route to `http://127.0.0.1:18787`; follow the [Cloudflare guide](cloudflare-tunnel.md) and keep the owner-only OAuth gateway in front.

The release workflow publishes multi-architecture images to `ghcr.io/geeksambhu/mygarmin` after the release binary and SBOM jobs pass. To use the published image, set `MYGARMIN_IMAGE` to the release tag and remove the `build:` section from the service.

The Compose file uses no external database, cache, or telemetry. Garmin data is not persisted by this preview. Docker Compose on macOS/Windows and `docker compose run mygarmin init` are not supported by this host-networking setup.
