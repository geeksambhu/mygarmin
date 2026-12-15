# Docker

A Docker image is not published yet. The following container design is for a future image; do not `docker pull` an unofficial MyGarmin image. On the Raspberry Pi deployment, the supported path today is the native ARM64 executable and systemd unit.

When container images are published, the MCP process must run non-root, keep its root filesystem read-only, bind to loopback, mount Garmin and origin credentials as Docker secrets, and store preferences in a persistent private volume. A tunnel/Portal must enforce owner-only access before any remote use. Do not build credentials into image layers or pass them in arguments.

The current source tree has not been validated in Docker, and no GHCR image is available.
