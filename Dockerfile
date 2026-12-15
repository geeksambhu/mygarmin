# syntax=docker/dockerfile:1@sha256:572cebbc2b15e6f84c077742952674889cb63cd5e9b80abdffcbe587b6f19183
FROM rust:1.100.1-bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85 AS builder
WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates ./crates
RUN cargo build --locked --release --package mygarmin

FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e
COPY --from=builder /src/target/release/mygarmin /usr/local/bin/mygarmin
RUN mkdir -p /var/lib/mygarmin && chown 65532:65532 /var/lib/mygarmin
ENV HOME=/var/lib/mygarmin
USER 65532:65532
EXPOSE 18787
ENTRYPOINT ["/usr/local/bin/mygarmin"]
CMD ["serve", "--http", "--bind", "127.0.0.1:18787"]
