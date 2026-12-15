# Performance notes

Measured on 2026-12-14 with Rust 1.100.1, macOS on Apple Silicon, release profile, and the locked dependency graph:

| Measurement | Result |
|---|---:|
| Release executable size | 9.3 MiB |
| `mygarmin --help` process startup, 20 warm runs | 5.78 ms p50, 14.16 ms p95 |

The macOS startup measurement uses wall-clock process launches from a local Python harness and excludes Garmin network time. The Raspberry Pi measurements below were taken on the Pi 4 over SSH using the `v0.1.0-alpha.9` ARM64 release binary, a loopback HTTP server, no Garmin requests, no cache, and synthetic-only credentials. Each run measured launch through `/readyz` readiness and sampled `/proc/<pid>/status` RSS after readiness.

| Raspberry Pi 4 measurement | Result |
|---|---:|
| HTTP startup to ready, 7 cold process launches | 8.01 ms median, 7.99 ms minimum, 46.54 ms maximum |
| Idle HTTP server resident memory, 7 samples | 8,532 KiB median, 8,536 KiB maximum |

These are small-sample machine-specific baselines, not performance guarantees. They exclude Garmin API latency and do not measure Docker overhead, sustained load, or cache-enabled memory. The release build uses Rust's optimized release profile; no LTO or size tuning has been enabled yet.
