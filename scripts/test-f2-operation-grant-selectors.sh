#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
checker="$repo_root/scripts/check-f2-operation-grant-selectors.sh"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/f2-operation-grants.XXXXXX")
trap 'rm -rf "$tmp"' EXIT HUP INT TERM

mkdir -p "$tmp/bin" "$tmp/valid/crates/core/src" "$tmp/valid/scripts"
cat > "$tmp/bin/cargo" <<EOF
#!/bin/sh
printf 'invoked\n' >> '$tmp/cargo-called'
EOF
chmod +x "$tmp/bin/cargo"

cat > "$tmp/valid/crates/core/src/runner_lease.rs" <<'EOF'
fn operation_grant_signing_bytes_are_stable_and_domain_separated() {}
fn operation_grant_checks_exact_status_stop_scope_and_pinned_key() {}
fn operation_grant_schema_is_strict_and_start_capability_cannot_be_reused() {}
EOF
cat > "$tmp/valid/scripts/gate-f2.sh" <<'EOF'
cargo test -p botbook-core operation_grant_signing_bytes_are_stable_and_domain_separated
cargo test -p botbook-core operation_grant_checks_exact_status_stop_scope_and_pinned_key
cargo test -p botbook-core operation_grant_schema_is_strict_and_start_capability_cannot_be_reused
EOF

PATH="$tmp/bin:$PATH" sh "$checker" --help > "$tmp/help.out"
rg -q -- '--check is static-only' "$tmp/help.out"
PATH="$tmp/bin:$PATH" sh "$checker" --check "$tmp/valid" > "$tmp/valid.out"
rg -q 'static check only; tests have not run' "$tmp/valid.out"
[ ! -e "$tmp/cargo-called" ]

sed '/operation_grant_checks_exact_status_stop_scope_and_pinned_key/d' \
    "$tmp/valid/scripts/gate-f2.sh" > "$tmp/missing-gate"
mv "$tmp/missing-gate" "$tmp/valid/scripts/gate-f2.sh"
if PATH="$tmp/bin:$PATH" sh "$checker" --check "$tmp/valid" > "$tmp/missing.out" 2>&1; then
    printf '%s\n' 'Expected missing gate selector to fail the check.' >&2
    exit 1
fi
rg -q 'MISSING GATE SELECTOR: operation_grant_checks_exact_status_stop_scope_and_pinned_key' "$tmp/missing.out"
rg -q 'Cargo was not invoked' "$tmp/missing.out"
[ ! -e "$tmp/cargo-called" ]

printf '%s\n' 'PASS: operation-grant selector check detects missing coverage and never invokes Cargo.'
