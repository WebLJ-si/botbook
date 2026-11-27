#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
gate="$repo_root/scripts/gate-f4-mailbox.sh"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/gate-f4-mailbox.XXXXXX")
trap 'rm -rf "$tmp"' EXIT HUP INT TERM

mkdir -p "$tmp/bin" "$tmp/repo/crates/store/src" "$tmp/repo/crates/api/src" "$tmp/repo/crates/store" "$tmp/repo/crates/drivers/tests" "$tmp/repo/crates/core/src" "$tmp/repo/crates/daemon/src/tests"
cat >"$tmp/bin/cargo" <<'EOF'
#!/bin/sh
printf 'cargo invoked\n' >>"$CARGO_MARKER"
exit 91
EOF
chmod +x "$tmp/bin/cargo"
export PATH="$tmp/bin:$PATH"
export CARGO_MARKER="$tmp/cargo-called"
export MAILBOX_GATE_REPO_ROOT="$tmp/repo"

# Help and check-only must not invoke Cargo.
"$gate" --help >/dev/null
cat >"$tmp/repo/crates/store/src/mail.rs" <<'EOF'
fn mail_rule_is_default_off_encrypted_bound_to_org_and_admin_scoped() {}
fn mail_activation_requires_explicit_cursor_and_worker_secret_is_currently_authorized() {}
fn mail_dispatch_is_atomic_single_owner_idempotent_revision_revocable_digest_bound_and_mail_provenance_safe() {}
fn disable_revokes_ciphertext_and_cursor_receipts_are_bounded_and_idempotent() {}
fn oversize_rejection_hash_size_and_cursor_commit_atomically_and_replay_once() {}
fn parser_receipts_are_metadata_only_atomic_and_idempotent() {}
fn mail_credential_rotation_is_revision_bound_encrypted_and_non_debuggable() {}
fn mail_uidvalidity_reset_is_admin_source_revision_and_epoch_bound() {}
fn mail_receipt_reservation_replays_across_restart_and_finalizes_with_cursor_atomically() {}
EOF
cat >"$tmp/repo/crates/api/src/mail.rs" <<'EOF'
fn mailbox_rule_routes_are_admin_only_default_off_and_never_return_credentials() {}
fn mailbox_rule_activation_requires_explicit_cursor_and_admin() {}
fn mail_credential_rotation_is_admin_only_and_write_only() {}
fn mail_rule_cursor_reset_is_admin_revision_and_source_bound() {}
EOF
cat >"$tmp/repo/crates/store/src/routes.rs" <<'EOF'
fn migration_22_to_46_restores_route_indexes_and_all_f3_tables() {}
EOF
cat >"$tmp/repo/crates/store/src/lib.rs" <<'EOF'
fn f3_lineage_fingerprint_fails_closed_on_sibling_migration_collisions() {}
EOF
cat >"$tmp/repo/crates/drivers/tests/imap_protocol_preflight.rs" <<'EOF'
fn io_imap_capability_discovery_uses_scripted_greeting_without_opening_network() {}
fn io_imap_fetch_literal_over_limit_errors_before_body_yield() {}
EOF
cat >"$tmp/repo/crates/drivers/tests/imap_tls_fixture.rs" <<'EOF'
fn local_tls_capability_only_accepts_generated_ca_and_closes_socket() {}
fn local_tls_rejects_an_untrusted_generated_ca() {}
fn local_tls_rejects_a_wrong_dns_hostname() {}
fn local_tls_rejects_synthetic_authentication_and_does_not_log_credentials() {}
fn cancelling_a_pending_local_tls_session_closes_its_socket() {}
EOF
cat >"$tmp/repo/crates/core/src/mail.rs" <<'EOF'
fn mail_parser_accepts_folded_utf8_headers_and_preserves_inert_body() {}
fn mail_parser_rejects_duplicate_security_headers() {}
fn mail_parser_rejects_oversized_header_and_body() {}
fn mail_parser_rejects_multipart_and_attachment_messages() {}
fn mail_parser_rejects_transfer_encodings_and_unknown_charsets() {}
fn mail_parser_rejects_invalid_utf8_and_control_characters() {}
fn mail_parser_rejects_missing_separator_and_malformed_header_lines() {}
fn bounded_raw_mail_fingerprint_binds_exact_bytes_and_rejects_over_cap() {}
EOF
cat >"$tmp/repo/crates/daemon/src/mailbox_worker.rs" <<'EOF'
fn bounded_bytes_rejects_before_appending_over_limit_chunks() {}
fn protocol_budget_bounds_single_reads_and_cumulative_handshake_bytes() {}
fn parser_failures_map_to_bounded_receipt_categories() {}
fn cancel_drops_inflight_transport_future_before_worker_returns() {}
fn uid_search_rejects_cursor_replay_duplicates_and_unbounded_batches() {}
fn timeout_drops_an_inflight_protocol_operation() {}
fn already_stopped_supervisor_exits_without_opening_a_rule_or_transport() {}
fn scripted_transport_delivers_one_uid_and_advances_only_after_atomic_commit() {}
fn revoked_rule_after_fetch_is_revalidated_before_receipt_write() {}
fn malformed_message_is_terminally_rejected_without_creating_a_task() {}
fn cancelling_fetch_closes_session_and_preserves_cursor_for_restart() {}
EOF
cat >"$tmp/repo/crates/daemon/src/tests/mailbox_worker_local_imap_fixture.rs" <<'EOF'
fn local_imap_tls_worker_dispatches_mail_to_room() {}
fn local_imap_tls_rejects_wrong_certificate_hostname_before_dispatch() {}
fn local_imap_worker_cancellation_during_greeting_closes_socket_and_keeps_cursor() {}
fn local_imap_auth_rejection_does_not_advance_or_dispatch() {}
fn local_imap_uidvalidity_change_fails_before_search_or_dispatch() {}
fn local_imap_malformed_select_response_fails_before_search_or_dispatch() {}
fn local_imap_malformed_message_is_recorded_without_task_creation() {}
fn local_imap_rejects_oversized_fetch_literal_before_receipt_or_dispatch() {}
EOF
"$gate" --check-only >"$tmp/check-output"
grep -Fq 'Rust verification: NOT DONE' "$tmp/check-output"
grep -Fq 'all forty-nine mailbox activation, dispatch, reservation, migration-lineage, io-imap, TLS, bounded-parser, worker-lifecycle and local-server selectors are present' "$tmp/check-output"
[ ! -e "$CARGO_MARKER" ]

# An unmet disk threshold must also stop before Cargo.
if MAILBOX_GATE_MIN_FREE_KB=999999999 "$gate" >"$tmp/space-output" 2>&1; then
    printf '%s\n' 'FAIL: impossible disk threshold unexpectedly passed.' >&2
    exit 1
fi
grep -Fq 'Rust verification: NOT DONE' "$tmp/space-output"
grep -Fq 'Cargo was not invoked' "$tmp/space-output"
[ ! -e "$CARGO_MARKER" ]

# Missing selectors must fail before Cargo is invoked.
sed '/disable_revokes_ciphertext/d' "$tmp/repo/crates/store/src/mail.rs" >"$tmp/mail.rs"
mv "$tmp/mail.rs" "$tmp/repo/crates/store/src/mail.rs"
if "$gate" --check-only >"$tmp/missing-output" 2>&1; then
    printf '%s\n' 'FAIL: missing selector unexpectedly passed preflight.' >&2
    exit 1
fi
grep -Fq 'MISSING SELECTOR: disable_revokes_ciphertext_and_cursor_receipts_are_bounded_and_idempotent' "$tmp/missing-output"
grep -Fq 'Cargo was not invoked' "$tmp/missing-output"
[ ! -e "$CARGO_MARKER" ]
printf '%s\n' 'fn disable_revokes_ciphertext_and_cursor_receipts_are_bounded_and_idempotent() {}' >>"$tmp/repo/crates/store/src/mail.rs"

# TLS selectors are mandatory and fail closed before Cargo.
sed '/local_tls_rejects_a_wrong_dns_hostname/d' "$tmp/repo/crates/drivers/tests/imap_tls_fixture.rs" >"$tmp/tls.rs"
mv "$tmp/tls.rs" "$tmp/repo/crates/drivers/tests/imap_tls_fixture.rs"
if "$gate" --check-only >"$tmp/tls-missing-output" 2>&1; then
    printf '%s\n' 'FAIL: missing TLS hostname selector unexpectedly passed preflight.' >&2
    exit 1
fi
grep -Fq 'MISSING SELECTOR: local_tls_rejects_a_wrong_dns_hostname' "$tmp/tls-missing-output"
grep -Fq 'Cargo was not invoked' "$tmp/tls-missing-output"
[ ! -e "$CARGO_MARKER" ]

printf '%s\n' 'fn local_tls_rejects_a_wrong_dns_hostname() {}' >>"$tmp/repo/crates/drivers/tests/imap_tls_fixture.rs"

# Bounded parser selectors are mandatory and fail closed before Cargo.
sed '/mail_parser_rejects_multipart_and_attachment_messages/d' "$tmp/repo/crates/core/src/mail.rs" >"$tmp/core-mail.rs"
mv "$tmp/core-mail.rs" "$tmp/repo/crates/core/src/mail.rs"
if "$gate" --check-only >"$tmp/parser-missing-output" 2>&1; then
    printf '%s\n' 'FAIL: missing bounded parser selector unexpectedly passed preflight.' >&2
    exit 1
fi
grep -Fq 'MISSING SELECTOR: mail_parser_rejects_multipart_and_attachment_messages' "$tmp/parser-missing-output"
grep -Fq 'Cargo was not invoked' "$tmp/parser-missing-output"
[ ! -e "$CARGO_MARKER" ]

printf '%s\n' 'fn mail_parser_rejects_multipart_and_attachment_messages() {}' >>"$tmp/repo/crates/core/src/mail.rs"

# Worker lifecycle and caps are mandatory and fail closed before Cargo.
sed '/cancel_drops_inflight_transport_future_before_worker_returns/d' "$tmp/repo/crates/daemon/src/mailbox_worker.rs" >"$tmp/worker.rs"
mv "$tmp/worker.rs" "$tmp/repo/crates/daemon/src/mailbox_worker.rs"
if "$gate" --check-only >"$tmp/worker-missing-output" 2>&1; then
    printf '%s\n' 'FAIL: missing mailbox worker cancellation selector unexpectedly passed preflight.' >&2
    exit 1
fi
grep -Fq 'MISSING SELECTOR: cancel_drops_inflight_transport_future_before_worker_returns' "$tmp/worker-missing-output"
grep -Fq 'Cargo was not invoked' "$tmp/worker-missing-output"
[ ! -e "$CARGO_MARKER" ]
printf '%s\n' 'fn cancel_drops_inflight_transport_future_before_worker_returns() {}' >>"$tmp/repo/crates/daemon/src/mailbox_worker.rs"

# The new cursor-reset selector is mandatory and also fails closed before Cargo.
sed '/mail_rule_cursor_reset_is_admin_revision_and_source_bound/d' "$tmp/repo/crates/api/src/mail.rs" >"$tmp/api.rs"
mv "$tmp/api.rs" "$tmp/repo/crates/api/src/mail.rs"
if "$gate" --check-only >"$tmp/reset-missing-output" 2>&1; then
    printf '%s\n' 'FAIL: missing cursor-reset selector unexpectedly passed preflight.' >&2
    exit 1
fi
grep -Fq 'MISSING SELECTOR: mail_rule_cursor_reset_is_admin_revision_and_source_bound' "$tmp/reset-missing-output"
grep -Fq 'Cargo was not invoked' "$tmp/reset-missing-output"
[ ! -e "$CARGO_MARKER" ]

printf '%s\n' 'fn mail_rule_cursor_reset_is_admin_revision_and_source_bound() {}' >>"$tmp/repo/crates/api/src/mail.rs"
sed '/mail_activation_requires_explicit_cursor_and_worker_secret_is_currently_authorized/d' "$tmp/repo/crates/store/src/mail.rs" >"$tmp/mail.rs"
mv "$tmp/mail.rs" "$tmp/repo/crates/store/src/mail.rs"
if "$gate" --check-only >"$tmp/activation-store-missing-output" 2>&1; then
    printf '%s\n' 'FAIL: missing worker activation selector unexpectedly passed preflight.' >&2
    exit 1
fi
grep -Fq 'MISSING SELECTOR: mail_activation_requires_explicit_cursor_and_worker_secret_is_currently_authorized' "$tmp/activation-store-missing-output"
grep -Fq 'Cargo was not invoked' "$tmp/activation-store-missing-output"
[ ! -e "$CARGO_MARKER" ]
printf '%s\n' 'fn mail_activation_requires_explicit_cursor_and_worker_secret_is_currently_authorized() {}' >>"$tmp/repo/crates/store/src/mail.rs"
sed '/mailbox_rule_activation_requires_explicit_cursor_and_admin/d' "$tmp/repo/crates/api/src/mail.rs" >"$tmp/api.rs"
mv "$tmp/api.rs" "$tmp/repo/crates/api/src/mail.rs"
if "$gate" --check-only >"$tmp/activation-api-missing-output" 2>&1; then
    printf '%s\n' 'FAIL: missing activation API selector unexpectedly passed preflight.' >&2
    exit 1
fi
grep -Fq 'MISSING SELECTOR: mailbox_rule_activation_requires_explicit_cursor_and_admin' "$tmp/activation-api-missing-output"
grep -Fq 'Cargo was not invoked' "$tmp/activation-api-missing-output"
[ ! -e "$CARGO_MARKER" ]
printf '%s\n' 'fn mailbox_rule_activation_requires_explicit_cursor_and_admin() {}' >>"$tmp/repo/crates/api/src/mail.rs"
sed '/io_imap_fetch_literal_over_limit_errors_before_body_yield/d' "$tmp/repo/crates/drivers/tests/imap_protocol_preflight.rs" >"$tmp/imap.rs"
mv "$tmp/imap.rs" "$tmp/repo/crates/drivers/tests/imap_protocol_preflight.rs"
if "$gate" --check-only >"$tmp/imap-missing-output" 2>&1; then
    printf '%s\n' 'FAIL: missing io-imap literal-cap selector unexpectedly passed preflight.' >&2
    exit 1
fi
grep -Fq 'MISSING SELECTOR: io_imap_fetch_literal_over_limit_errors_before_body_yield' "$tmp/imap-missing-output"
grep -Fq 'Cargo was not invoked' "$tmp/imap-missing-output"
[ ! -e "$CARGO_MARKER" ]
printf '%s\n' 'fn io_imap_fetch_literal_over_limit_errors_before_body_yield() {}' >>"$tmp/repo/crates/drivers/tests/imap_protocol_preflight.rs"
sed '/parser_receipts_are_metadata_only_atomic_and_idempotent/d' "$tmp/repo/crates/store/src/mail.rs" >"$tmp/mail.rs"
mv "$tmp/mail.rs" "$tmp/repo/crates/store/src/mail.rs"
if "$gate" --check-only >"$tmp/receipt-missing-output" 2>&1; then
    printf '%s\n' 'FAIL: missing generic receipt selector unexpectedly passed preflight.' >&2
    exit 1
fi
grep -Fq 'MISSING SELECTOR: parser_receipts_are_metadata_only_atomic_and_idempotent' "$tmp/receipt-missing-output"
grep -Fq 'Cargo was not invoked' "$tmp/receipt-missing-output"
[ ! -e "$CARGO_MARKER" ]

printf '%s\n' 'fn parser_receipts_are_metadata_only_atomic_and_idempotent() {}' >>"$tmp/repo/crates/store/src/mail.rs"
sed '/mail_receipt_reservation_replays_across_restart_and_finalizes_with_cursor_atomically/d' "$tmp/repo/crates/store/src/mail.rs" >"$tmp/mail.rs"
mv "$tmp/mail.rs" "$tmp/repo/crates/store/src/mail.rs"
if "$gate" --check-only >"$tmp/reservation-missing-output" 2>&1; then
    printf '%s\n' 'FAIL: missing reservation selector unexpectedly passed preflight.' >&2
    exit 1
fi
grep -Fq 'MISSING SELECTOR: mail_receipt_reservation_replays_across_restart_and_finalizes_with_cursor_atomically' "$tmp/reservation-missing-output"
grep -Fq 'Cargo was not invoked' "$tmp/reservation-missing-output"
[ ! -e "$CARGO_MARKER" ]
printf '%s\n' 'fn mail_receipt_reservation_replays_across_restart_and_finalizes_with_cursor_atomically() {}' >>"$tmp/repo/crates/store/src/mail.rs"
sed '/mail_credential_rotation_is_admin_only_and_write_only/d' "$tmp/repo/crates/api/src/mail.rs" >"$tmp/api.rs"
mv "$tmp/api.rs" "$tmp/repo/crates/api/src/mail.rs"
if "$gate" --check-only >"$tmp/rotation-missing-output" 2>&1; then
    printf '%s\n' 'FAIL: missing credential-rotation selector unexpectedly passed preflight.' >&2
    exit 1
fi
grep -Fq 'MISSING SELECTOR: mail_credential_rotation_is_admin_only_and_write_only' "$tmp/rotation-missing-output"
grep -Fq 'Cargo was not invoked' "$tmp/rotation-missing-output"
[ ! -e "$CARGO_MARKER" ]
printf '%s\n' 'fn mail_credential_rotation_is_admin_only_and_write_only() {}' >>"$tmp/repo/crates/api/src/mail.rs"

# Migration lineage selector is mandatory and fails before Cargo.
sed '/f3_lineage_fingerprint_fails_closed_on_sibling_migration_collisions/d' "$tmp/repo/crates/store/src/lib.rs" >"$tmp/lib.rs"
mv "$tmp/lib.rs" "$tmp/repo/crates/store/src/lib.rs"
if "$gate" --check-only >"$tmp/lineage-missing-output" 2>&1; then
    printf '%s\n' 'FAIL: missing migration-lineage selector unexpectedly passed preflight.' >&2
    exit 1
fi
grep -Fq 'MISSING SELECTOR: f3_lineage_fingerprint_fails_closed_on_sibling_migration_collisions' "$tmp/lineage-missing-output"
grep -Fq 'Cargo was not invoked' "$tmp/lineage-missing-output"
[ ! -e "$CARGO_MARKER" ]
printf '%s\n' 'fn f3_lineage_fingerprint_fails_closed_on_sibling_migration_collisions() {}' >>"$tmp/repo/crates/store/src/lib.rs"

# The exact-byte digest binding and mail-author provenance regression is mandatory.
sed '/mail_dispatch_is_atomic_single_owner_idempotent_revision_revocable_digest_bound_and_mail_provenance_safe/d' "$tmp/repo/crates/store/src/mail.rs" >"$tmp/mail.rs"
mv "$tmp/mail.rs" "$tmp/repo/crates/store/src/mail.rs"
if "$gate" --check-only >"$tmp/dispatch-missing-output" 2>&1; then
    printf '%s\n' 'FAIL: missing mail-dispatch safety selector unexpectedly passed preflight.' >&2
    exit 1
fi
grep -Fq 'MISSING SELECTOR: mail_dispatch_is_atomic_single_owner_idempotent_revision_revocable_digest_bound_and_mail_provenance_safe' "$tmp/dispatch-missing-output"
grep -Fq 'Cargo was not invoked' "$tmp/dispatch-missing-output"
[ ! -e "$CARGO_MARKER" ]
printf '%s\n' 'fn mail_dispatch_is_atomic_single_owner_idempotent_revision_revocable_digest_bound_and_mail_provenance_safe() {}' >>"$tmp/repo/crates/store/src/mail.rs"

# The end-to-end loopback dispatch selector is mandatory and fails closed before Cargo.
sed '/local_imap_tls_worker_dispatches_mail_to_room/d' "$tmp/repo/crates/daemon/src/tests/mailbox_worker_local_imap_fixture.rs" >"$tmp/local-imap.rs"
mv "$tmp/local-imap.rs" "$tmp/repo/crates/daemon/src/tests/mailbox_worker_local_imap_fixture.rs"
if "$gate" --check-only >"$tmp/local-imap-missing-output" 2>&1; then
    printf '%s\n' 'FAIL: missing local IMAP dispatch selector unexpectedly passed preflight.' >&2
    exit 1
fi
grep -Fq 'MISSING SELECTOR: local_imap_tls_worker_dispatches_mail_to_room' "$tmp/local-imap-missing-output"
grep -Fq 'Cargo was not invoked' "$tmp/local-imap-missing-output"
[ ! -e "$CARGO_MARKER" ]

printf '%s\n' 'PASS: mailbox gate help/check-only avoid Cargo, and missing activation/dispatch/digest/provenance/receipt/reset/rotation/migration-lineage/io-imap/TLS/parser/worker/local-server selectors fail before Cargo.'
