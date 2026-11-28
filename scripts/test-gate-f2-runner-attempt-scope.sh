#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
gate="$repo_root/scripts/gate-f2-runner-attempt-scope.sh"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/gate-f2-attempt-scope.XXXXXX")
trap 'rm -rf "$tmp"' EXIT HUP INT TERM

mkdir -p "$tmp/bin" "$tmp/valid/crates/core/src" "$tmp/valid/crates/store/src"
printf '#!/bin/sh\nprintf invoked > "%s"\n' "$tmp/cargo-called" > "$tmp/bin/cargo"
chmod +x "$tmp/bin/cargo"

cat > "$tmp/valid/crates/core/src/runner_lease.rs" <<'EOF'
const TEST_DOMAIN: &[u8] = b"botbook-runner-capability-v2\0";
pub attempt_id: Uuid,
fn capability_claim_schema_rejects_unknown_and_duplicate_fields() {}
fn signed_capability_checks_pinned_key_and_rejects_tampering() {}
fn signed_capability_rejects_tampering_for_each_signed_claim() {}
fn signed_capability_debug_redacts_signature_and_claim_identifiers() {}
fn signed_capability_rejects_invalid_times_and_signature_encoding() {}
fn identical_start_replay_after_terminal_state_preserves_that_state() {}
EOF
cat > "$tmp/valid/crates/store/src/runner_lease_ledger.rs" <<'EOF'
fn start_is_durable_and_exact_replay_returns_original_lease() {}
fn changed_claims_or_reused_jti_conflict() {}
fn scope_and_live_actor_are_revalidated_inside_write() {}
fn transitions_are_audited_cas_bound_and_survive_reopen() {}
fn exact_expiry_replay_persists_expired_state() {}
fn audit_failure_rolls_back_revocation_transition() {}
fn stale_attempt_after_recovery_is_rejected() {}
fn ledger_entry_debug_omits_attempt_and_capability_identifiers() {}
EOF

PATH="$tmp/bin:$PATH" "$gate" --help >/dev/null
PATH="$tmp/bin:$PATH" "$gate" --check-selectors "$tmp/valid" > "$tmp/valid.out"
rg -q 'static check only; tests have not run' "$tmp/valid.out"
[ ! -e "$tmp/cargo-called" ]

sed '/fn stale_attempt_after_recovery_is_rejected()/d' \
    "$tmp/valid/crates/store/src/runner_lease_ledger.rs" > "$tmp/missing.rs"
mv "$tmp/missing.rs" "$tmp/valid/crates/store/src/runner_lease_ledger.rs"
if PATH="$tmp/bin:$PATH" "$gate" --check-selectors "$tmp/valid" > "$tmp/missing.out" 2>&1; then
    printf '%s\n' 'Expected missing selector to fail the preflight.' >&2
    exit 1
fi
rg -q 'MISSING: stale_attempt_after_recovery_is_rejected' "$tmp/missing.out"
rg -q 'no Cargo command was run' "$tmp/missing.out"
[ ! -e "$tmp/cargo-called" ]

printf '%s\n' 'PASS: attempt-scope selector preflight detects missing coverage and check-only never invokes Cargo.'
