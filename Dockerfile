# Development/mock image. Desktop ARM64 smoke tested; real CLI execution remains unavailable.
FROM rust:1-bookworm AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY i18n ./i18n
RUN cargo build --locked --release -p botbook-daemon

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl util-linux \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /build/target/release/botbookd /usr/local/bin/botbookd
COPY --from=build /build/target/release/serverctl /usr/local/bin/serverctl
COPY docker/entrypoint.sh /usr/local/bin/entrypoint
COPY third-party-notices /usr/share/doc/botbook/third-party-notices
ENV DATA_DIR=/data PUID=1000 PGID=1000 BIND_ADDR=127.0.0.1:8080
VOLUME ["/data"]
HEALTHCHECK --interval=30s --timeout=3s CMD test "$(curl --silent --output /dev/null --write-out '%{http_code}' http://127.0.0.1:8080/health)" = 401
ENTRYPOINT ["/usr/local/bin/entrypoint"]
CMD ["botbookd"]
