# Contributing

Use stable Rust (edition 2024). Submit focused changes with tests for parsers, endpoint mappings, and security boundaries. Keep Garmin API paths grounded in the current official Personal API Swagger and document source/date when adding support.

Before submitting, run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, and `cargo test --workspace --all-features --locked`. Use fake fixtures only. Never commit keys, OAuth tokens, FIT exports, routes, device IDs, or health records. Do not add private Garmin Connect endpoints or username/password authentication.
