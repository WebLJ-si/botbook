#!/bin/sh
# Build and push linux/amd64 Botbook image to GitHub Container Registry (GHCR)
# for TrueNAS SCALE (`docker compose -f compose.truenas.yaml pull`).
# Publishes only a clean checkout that passes scripts/check-core.sh.
set -eu
cd "$(dirname "$0")/.."

IMAGE="${BOTBOOK_IMAGE:-ghcr.io/weblj-si/botbook:latest}"
PLATFORMS="${BOTBOOK_PLATFORMS:-linux/amd64}"

changes="$(git status --porcelain)"
if [ -n "$changes" ]; then
    printf '%s\n' 'Refusing to publish: the working tree has uncommitted or untracked files.' >&2
    exit 1
fi
# The commit tag has the same form as the one the publish workflow adds.
case "${IMAGE##*/}" in
    *:*) NAME="${IMAGE%:*}" ;;
    *) NAME="$IMAGE" ;;
esac
COMMIT_IMAGE="$NAME:sha-$(git rev-parse --short=7 HEAD)"

sh scripts/check-core.sh

if command -v gh >/dev/null 2>&1; then
    GH_USER="$(gh api user -q .login)"
    gh auth token | docker login ghcr.io -u "$GH_USER" --password-stdin
    # The token must not stay in the Docker configuration, whether or not the push works.
    trap 'docker logout ghcr.io' EXIT
    trap 'exit 1' HUP INT TERM
else
    printf '%s\n' "gh CLI not found; ensure you already ran 'docker login ghcr.io'." >&2
fi

docker buildx build \
    --platform "$PLATFORMS" \
    --label "org.opencontainers.image.source=https://github.com/WebLJ-si/botbook" \
    -t "$IMAGE" \
    -t "$COMMIT_IMAGE" \
    --push \
    . || exit 1

printf 'Published %s and %s (%s)\n' "$IMAGE" "$COMMIT_IMAGE" "$PLATFORMS"
