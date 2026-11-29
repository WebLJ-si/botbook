#!/bin/sh
# Build and push linux/amd64 Botbook image to GitHub Container Registry (GHCR)
# for TrueNAS SCALE (`docker compose -f compose.truenas.yaml pull`).
set -eu

IMAGE="${BOTBOOK_IMAGE:-ghcr.io/weblj-si/botbook:latest}"
PLATFORMS="${BOTBOOK_PLATFORMS:-linux/amd64}"

if command -v gh >/dev/null 2>&1; then
    GH_USER="$(gh api user -q .login)"
    gh auth token | docker login ghcr.io -u "$GH_USER" --password-stdin
else
    printf '%s\n' "gh CLI not found; ensure you already ran 'docker login ghcr.io'." >&2
fi

docker buildx build \
    --platform "$PLATFORMS" \
    --label "org.opencontainers.image.source=https://github.com/WebLJ-si/botbook" \
    -t "$IMAGE" \
    --push \
    .

printf 'Published %s (%s)\n' "$IMAGE" "$PLATFORMS"
