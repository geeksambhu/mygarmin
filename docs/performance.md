# Performance notes

Measured on 2026-12-14 with Rust 1.100.1, macOS on Apple Silicon, release profile, and the locked dependency graph:

| Measurement | Result |
|---|---:|
| Release executable size | 9.3 MiB |
| `mygarmin --help` process startup, 20 warm runs | 5.78 ms p50, 14.16 ms p95 |

The startup measurement uses wall-clock process launches from a local Python harness and excludes Garmin network time. It is a baseline, not a cross-platform benchmark. Idle server memory, Raspberry Pi performance, and end-to-end Garmin latency have not been measured. The release build uses Rust's optimized release profile; no LTO or size tuning has been enabled yet.
