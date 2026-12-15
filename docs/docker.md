# Docker Compose (Linux)

Build and run the same loopback-only HTTP MCP server using Docker Compose on Linux and Raspberry Pi OS 64-bit. `compose.yaml` uses host networking so the process can bind to `127.0.0.1`; Docker Desktop host networking varies by version and is not covered here. The Dockerfile pins official Rust and Debian multi-architecture image digests, builds with the committed Cargo lockfile, and runs the binary as an unprivileged UID. The root filesystem is read-only, capabilities are dropped, and no ports are published on all interfaces.

## Configure

1. Install Docker Engine with Compose v2 from the official Docker distribution for your OS.
2. Copy `.env.docker.example` to `.env`. Set `MYGARMIN_UID` and `MYGARMIN_GID` to the owner IDs for the host files (`id -u` and `id -g`), create `secrets` and `data` directories with mode `0700`, and set an exact `MYGARMIN_ALLOWED_HOSTS` value for the Cloudflare Tunnel origin hostname if using a tunnel.
3. Run `mygarmin init` on the host with `MYGARMIN_CONFIG=./config.json`, `MYGARMIN_API_KEY_FILE=./secrets/garmin-personal-api.key`, and `MYGARMIN_CACHE_KEY_FILE=./secrets/cache-encryption.key`. The wizard accepts the Garmin key hidden, records timezone/units and optional training goals, and creates a separate random cache key when encrypted caching is enabled. It writes the config as a mode-`0600` file; keep its owner aligned with the service UID/GID. Keep the cache key file present because Compose mounts it as a secret even if cache persistence is disabled. The Compose config can also be edited to set `cache_enabled` to `false` for no-persistence mode.
4. Create an independent random origin bearer file at `secrets/http-origin-token`. Set the Garmin API key, cache encryption key, and origin bearer files to mode `0600`, owned by the UID/GID configured in `.env`. These are mounted as Compose secrets and are never passed as environment values or command arguments.
5. Build and start the service:

```sh
docker compose --env-file .env up -d
```

Compose pulls the published release image by default. To build from the checked-out source instead, use `docker compose --env-file .env up -d --build`.

6. Confirm the origin listener is available only on loopback at `127.0.0.1:18787`. `/readyz` returns unavailable until the config and Garmin key are valid. A configured Cloudflare Tunnel can route to `http://127.0.0.1:18787`; follow the [Cloudflare guide](cloudflare-tunnel.md) and keep the owner-only OAuth gateway in front.

The release workflow publishes multi-architecture images to `ghcr.io/geeksambhu/mygarmin` after the release binary and SBOM jobs pass. To use the published image, set `MYGARMIN_IMAGE` to the release tag and remove the `build:` section from the service.

The Compose file uses an encrypted local SQLite cache in the host `data` directory when `cache_enabled` is true; the example config defaults it off. The host bind mount keeps ownership aligned with the configured non-root UID/GID. There is no external database or telemetry. Docker Compose on macOS/Windows and interactive `docker compose run mygarmin init` are not supported by this host-networking setup. Keep a separate backup of the cache key if you back up the encrypted data directory; the health records cannot be recovered without it.
