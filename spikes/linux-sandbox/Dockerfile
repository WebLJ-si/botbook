FROM rust:1-bookworm AS build
WORKDIR /probe
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN rustup component add rustfmt clippy
RUN cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo build --locked --release
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends bubblewrap \
    && rm -rf /var/lib/apt/lists/* \
    && mkdir /allowed /blocked && printf 'sentinel' > /blocked/secret && chown 65532:65532 /allowed
COPY --from=build /probe/target/release/botbook-landlock-spike /usr/local/bin/probe
USER 65532:65532
CMD ["/usr/local/bin/probe"]
