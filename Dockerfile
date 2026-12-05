# Provider CLIs are installed, but execution remains gated by the runtime sandbox probe and login.
FROM rust:1.99.1-bookworm@sha256:e6f2cff35d0f309acf8433b4f05878ed77092602c5065cc81801177da0bb3a9c AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY i18n ./i18n
COPY web ./web
RUN cargo build --locked --release -p botbook-daemon -p botbook-sandbox

FROM caddy:2.11.8-alpine@sha256:f6228111e5fafa1a5238258d0858e103f10599b8d1659a146e7726681a002bb9 AS gateway

FROM docker:27-cli@sha256:851f91d241214e7c6db86513b270d58776379aacc5eb9c4a87e5b47115e3065c AS dockercli

FROM node:22.23.5-bookworm-slim@sha256:e9f565d32859f0cbfb52125eafe8be39390f24dac302dc3cdf566e8ba3ab21ee
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl util-linux findutils \
    && rm -rf /var/lib/apt/lists/*
RUN npm install --global --omit=dev --no-audit --no-fund --cache /tmp/npm-install \
    @anthropic-ai/claude-code@2.1.220 @openai/codex@0.146.0 \
    && rm -rf /tmp/npm-install
COPY --from=build /build/target/release/botbookd /usr/local/bin/botbookd
COPY --from=build /build/target/release/serverctl /usr/local/bin/serverctl
COPY --from=build /build/target/release/botbook-sandbox /usr/local/bin/botbook-sandbox
COPY --from=gateway /usr/bin/caddy /usr/local/bin/caddy
COPY --from=dockercli /usr/local/bin/docker /usr/local/bin/docker
COPY docker/entrypoint.sh /usr/local/bin/entrypoint
COPY docker/run-stack.sh /usr/local/bin/run-stack
COPY docker/Caddyfile /etc/botbook/Caddyfile
COPY third-party-notices /usr/share/doc/botbook/third-party-notices
ENV DATA_DIR=/data PUID=1000 PGID=1000 BIND_ADDR=127.0.0.1:8080 \
    HOME=/data/home XDG_DATA_HOME=/data/caddy/data XDG_CONFIG_HOME=/data/caddy/config \
    XDG_CACHE_HOME=/data/cache XDG_STATE_HOME=/data/state NPM_CONFIG_CACHE=/data/cache/npm \
    TMPDIR=/data/tmp
EXPOSE 8090
VOLUME ["/data"]
HEALTHCHECK --interval=30s --timeout=3s CMD test "$(curl --silent --output /dev/null --write-out '%{http_code}' http://127.0.0.1:8090/health)" = 401
ENTRYPOINT ["/usr/local/bin/entrypoint"]
CMD ["serve"]
