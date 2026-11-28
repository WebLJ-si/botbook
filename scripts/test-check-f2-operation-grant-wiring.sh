#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
checker="$repo_root/scripts/check-f2-operation-grant-wiring.sh"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/f2-operation-wiring.XXXXXX")
trap 'rm -rf "$tmp"' EXIT HUP INT TERM

mkdir -p "$tmp/bin" "$tmp/source/crates/core/src" \
    "$tmp/source/crates/api/src" "$tmp/source/crates/api/tests" \
    "$tmp/source/crates/daemon/src" "$tmp/source/crates/drivers/src" \
    "$tmp/source/docs"
cat > "$tmp/bin/cargo" <<EOF
#!/bin/sh
printf 'invoked\n' >> '$tmp/cargo-called'
EOF
chmod +x "$tmp/bin/cargo"

cat > "$tmp/source/crates/core/src/runner_lease.rs" <<'EOF'
pub enum RunnerLeaseOperation {}
pub struct RunnerLeaseOperationContext;
pub struct RunnerLeaseOperationClaims;
pub struct SignedRunnerLeaseOperationGrant;
EOF
for file in crates/api/src/lib.rs crates/daemon/src/lib.rs crates/drivers/src/lib.rs; do
    : > "$tmp/source/$file"
done

PATH="$tmp/bin:$PATH" sh "$checker" --help > "$tmp/help.out"
rg -q 'Static source guard only' "$tmp/help.out"
printf '%s\n' 'Docs may describe SignedRunnerLeaseOperationGrant.' > "$tmp/source/docs/runner.md"
printf '%s\n' 'fn test_operation_grant_contract() {}' > "$tmp/source/crates/api/tests/runner.rs"
PATH="$tmp/bin:$PATH" sh "$checker" --check "$tmp/source" > "$tmp/valid.out"
rg -q 'LIMIT: static source guard' "$tmp/valid.out"
[ ! -e "$tmp/cargo-called" ]

printf '%s\n' 'use botbook_core::runner_lease::SignedRunnerLeaseOperationGrant;' \
    > "$tmp/source/crates/daemon/src/lib.rs"
if PATH="$tmp/bin:$PATH" sh "$checker" --check "$tmp/source" > "$tmp/wired.out" 2>&1; then
    printf '%s\n' 'Expected daemon wiring to fail the source guard.' >&2
    exit 1
fi
rg -q 'FORBIDDEN: operation-grant contract is wired' "$tmp/wired.out"
[ ! -e "$tmp/cargo-called" ]

: > "$tmp/source/crates/daemon/src/lib.rs"
rm "$tmp/source/crates/core/src/runner_lease.rs"
if PATH="$tmp/bin:$PATH" sh "$checker" --check "$tmp/source" > "$tmp/missing.out" 2>&1; then
    printf '%s\n' 'Expected missing core definition to fail closed.' >&2
    exit 1
fi
rg -q 'MISSING: expected core contract definition' "$tmp/missing.out"
[ ! -e "$tmp/cargo-called" ]

printf '%s\n' 'PASS: operation-grant source guard rejects production wiring, allows docs/standalone tests, and never invokes Cargo.'
