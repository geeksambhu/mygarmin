# Performance notes

Measured on 2026-12-14 with Rust 1.100.1, macOS on Apple Silicon, release profile, and the locked dependency graph:

| Measurement | Result |
|---|---:|
| Release executable size | 9.3 MiB |
| `mygarmin --help` process startup, 20 warm runs | 5.78 ms p50, 14.16 ms p95 |

The macOS startup measurement uses wall-clock process launches from a local Python harness and excludes Garmin network time. The Pi 4 measurements below are a historical baseline taken over SSH on 2026-12-15 with the `v0.1.0-alpha.10` ARM64 release binary, before the Cloudflare Managed OAuth changes in alpha.11. The test used a loopback HTTP server, no Garmin requests, no cache, and synthetic credentials. Seven cold launches measured process start through `/readyz`; RSS was sampled three times after readiness in each run. The latest alpha.11 ARM64 binary was verified on the Pi with `--version` and synthetic demo mode; fresh startup and OAuth latency measurements have not yet been collected.

| Raspberry Pi 4 measurement | Result |
|---|---:|
| HTTP startup to ready, 7 cold process launches | 15.47 ms median, 15.00 ms minimum, 44.64 ms maximum |
| Idle HTTP server resident memory, 21 samples | 8,416 KiB median, 8,420 KiB maximum |

These are small-sample machine-specific baselines, not performance guarantees. They exclude Garmin API latency and do not measure Docker overhead, sustained load, or cache-enabled memory. The release build uses Rust's optimized release profile; no LTO or size tuning has been enabled yet.
