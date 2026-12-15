# Docker

Docker deployment is not implemented or tested in this preview. Do not place this build behind a public endpoint: the executable has no remote HTTP transport or owner-only OAuth.

A future container release must run non-root with a read-only root filesystem, bind locally, use a mode-restricted secret file mounted as a Docker secret, and keep Garmin and OAuth data out of image layers. Container images are not published.
