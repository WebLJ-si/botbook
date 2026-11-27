#!/bin/sh
set -eu

usage() {
    cat <<'EOF'
Usage: scripts/gate-f4-mailbox.sh [--help | --check-only]

Run focused Rust tests for the default-off mailbox rule metadata contract,
in-memory io-imap protocol bounds, a local generated-CA TLS IMAP server fixture,
and bounded mailbox worker lifecycle/cap handling. The end-to-end fixture binds
only to an ephemeral loopback port, uses synthetic credentials, and exercises
AUTHENTICATE, SELECT, UID SEARCH, bounded FETCH streaming, and atomic task/room
dispatch through a test-only connector. No production connector is wired.
This is not the F4 phase gate and does not verify external polling, full MIME
decoding, SMTP, or live mail compatibility.

Options:
  --help        Show this help without invoking Cargo.
  --check-only  Verify the forty-one expected Rust test selectors without invoking
                Cargo. Rust verification remains NOT DONE.

Run mode requires MAILBOX_GATE_MIN_FREE_KB available disk space (default
5242880 KiB / 5 GiB) before Cargo starts. This focused gate does not replace
workspace fmt, Clippy, tests, cargo-deny, or scripts/gate-f4.sh.
EOF
}

case "${1-}" in
    --help|-h) usage; exit 0 ;;
    --check-only) check_only=1 ;;
    "") check_only=0 ;;
    *) usage >&2; exit 2 ;;
esac
[ "$#" -le 1 ] || { usage >&2; exit 2; }

repo_root=${MAILBOX_GATE_REPO_ROOT:-$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)}

check_selector() {
    file=$1
    selector=$2
    if [ ! -f "$repo_root/$file" ] || ! grep -Fq "fn $selector" "$repo_root/$file"; then
        printf 'MISSING SELECTOR: %s (%s)\n' "$selector" "$file" >&2
        return 1
    fi
}

if ! check_selector crates/store/src/mail.rs mail_rule_is_default_off_encrypted_bound_to_org_and_admin_scoped \
    || ! check_selector crates/store/src/mail.rs mail_activation_requires_explicit_cursor_and_worker_secret_is_currently_authorized \
    || ! check_selector crates/store/src/mail.rs mail_dispatch_is_atomic_single_owner_idempotent_revision_revocable_digest_bound_and_mail_provenance_safe \
    || ! check_selector crates/store/src/mail.rs disable_revokes_ciphertext_and_cursor_receipts_are_bounded_and_idempotent \
    || ! check_selector crates/store/src/mail.rs oversize_rejection_hash_size_and_cursor_commit_atomically_and_replay_once \
    || ! check_selector crates/store/src/mail.rs parser_receipts_are_metadata_only_atomic_and_idempotent \
    || ! check_selector crates/store/src/mail.rs mail_credential_rotation_is_revision_bound_encrypted_and_non_debuggable \
    || ! check_selector crates/store/src/mail.rs mail_uidvalidity_reset_is_admin_source_revision_and_epoch_bound \
    || ! check_selector crates/store/src/mail.rs mail_receipt_reservation_replays_across_restart_and_finalizes_with_cursor_atomically \
    || ! check_selector crates/api/src/mail.rs mailbox_rule_routes_are_admin_only_default_off_and_never_return_credentials \
    || ! check_selector crates/api/src/mail.rs mailbox_rule_activation_requires_explicit_cursor_and_admin \
    || ! check_selector crates/api/src/mail.rs mail_credential_rotation_is_admin_only_and_write_only \
    || ! check_selector crates/api/src/mail.rs mail_rule_cursor_reset_is_admin_revision_and_source_bound \
    || ! check_selector crates/store/src/routes.rs migration_22_to_46_restores_route_indexes_and_all_f3_tables \
    || ! check_selector crates/store/src/lib.rs f3_lineage_fingerprint_fails_closed_on_sibling_migration_collisions \
    || ! check_selector crates/drivers/tests/imap_protocol_preflight.rs io_imap_capability_discovery_uses_scripted_greeting_without_opening_network \
    || ! check_selector crates/drivers/tests/imap_protocol_preflight.rs io_imap_fetch_literal_over_limit_errors_before_body_yield \
    || ! check_selector crates/drivers/tests/imap_tls_fixture.rs local_tls_capability_only_accepts_generated_ca_and_closes_socket \
    || ! check_selector crates/drivers/tests/imap_tls_fixture.rs local_tls_rejects_an_untrusted_generated_ca \
    || ! check_selector crates/drivers/tests/imap_tls_fixture.rs local_tls_rejects_a_wrong_dns_hostname \
    || ! check_selector crates/drivers/tests/imap_tls_fixture.rs local_tls_rejects_synthetic_authentication_and_does_not_log_credentials \
    || ! check_selector crates/drivers/tests/imap_tls_fixture.rs cancelling_a_pending_local_tls_session_closes_its_socket \
    || ! check_selector crates/core/src/mail.rs mail_parser_accepts_folded_utf8_headers_and_preserves_inert_body \
    || ! check_selector crates/core/src/mail.rs mail_parser_rejects_duplicate_security_headers \
    || ! check_selector crates/core/src/mail.rs mail_parser_rejects_oversized_header_and_body \
    || ! check_selector crates/core/src/mail.rs mail_parser_rejects_multipart_and_attachment_messages \
    || ! check_selector crates/core/src/mail.rs mail_parser_rejects_transfer_encodings_and_unknown_charsets \
    || ! check_selector crates/core/src/mail.rs mail_parser_rejects_invalid_utf8_and_control_characters \
    || ! check_selector crates/core/src/mail.rs mail_parser_rejects_missing_separator_and_malformed_header_lines \
    || ! check_selector crates/core/src/mail.rs bounded_raw_mail_fingerprint_binds_exact_bytes_and_rejects_over_cap \
    || ! check_selector crates/daemon/src/mailbox_worker.rs bounded_bytes_rejects_before_appending_over_limit_chunks \
    || ! check_selector crates/daemon/src/mailbox_worker.rs protocol_budget_bounds_single_reads_and_cumulative_handshake_bytes \
    || ! check_selector crates/daemon/src/mailbox_worker.rs parser_failures_map_to_bounded_receipt_categories \
    || ! check_selector crates/daemon/src/mailbox_worker.rs cancel_drops_inflight_transport_future_before_worker_returns \
    || ! check_selector crates/daemon/src/mailbox_worker.rs uid_search_rejects_cursor_replay_duplicates_and_unbounded_batches \
    || ! check_selector crates/daemon/src/mailbox_worker.rs timeout_drops_an_inflight_protocol_operation \
    || ! check_selector crates/daemon/src/mailbox_worker.rs already_stopped_supervisor_exits_without_opening_a_rule_or_transport \
    || ! check_selector crates/daemon/src/mailbox_worker.rs scripted_transport_delivers_one_uid_and_advances_only_after_atomic_commit \
    || ! check_selector crates/daemon/src/mailbox_worker.rs revoked_rule_after_fetch_is_revalidated_before_receipt_write \
    || ! check_selector crates/daemon/src/mailbox_worker.rs malformed_message_is_terminally_rejected_without_creating_a_task \
    || ! check_selector crates/daemon/src/mailbox_worker.rs cancelling_fetch_closes_session_and_preserves_cursor_for_restart \
    || ! check_selector crates/daemon/src/tests/mailbox_worker_local_imap_fixture.rs local_imap_tls_worker_dispatches_mail_to_room \
    || ! check_selector crates/daemon/src/tests/mailbox_worker_local_imap_fixture.rs local_imap_tls_rejects_wrong_certificate_hostname_before_dispatch \
    || ! check_selector crates/daemon/src/tests/mailbox_worker_local_imap_fixture.rs local_imap_worker_cancellation_during_greeting_closes_socket_and_keeps_cursor \
    || ! check_selector crates/daemon/src/tests/mailbox_worker_local_imap_fixture.rs local_imap_auth_rejection_does_not_advance_or_dispatch \
    || ! check_selector crates/daemon/src/tests/mailbox_worker_local_imap_fixture.rs local_imap_uidvalidity_change_fails_before_search_or_dispatch \
    || ! check_selector crates/daemon/src/tests/mailbox_worker_local_imap_fixture.rs local_imap_malformed_select_response_fails_before_search_or_dispatch \
    || ! check_selector crates/daemon/src/tests/mailbox_worker_local_imap_fixture.rs local_imap_malformed_message_is_recorded_without_task_creation \
    || ! check_selector crates/daemon/src/tests/mailbox_worker_local_imap_fixture.rs local_imap_rejects_oversized_fetch_literal_before_receipt_or_dispatch; then
    printf '%s\n' 'FAIL: mailbox selector preflight; Cargo was not invoked.' >&2
    printf '%s\n' 'Rust verification: NOT DONE.' >&2
    exit 1
fi

if [ "$check_only" -eq 1 ]; then
    printf '%s\n' 'PASS: all forty-nine mailbox activation, dispatch, reservation, migration-lineage, io-imap, TLS, bounded-parser, worker-lifecycle and local-server selectors are present.'
    printf '%s\n' 'Rust verification: NOT DONE (selector presence only; Cargo was not invoked).'
    printf '%s\n' 'F4 remains PARTIAL: the bounded protocol path is verified only against a test-only loopback server; production connector/startup, outbound destination policy, full MIME decoding, SMTP, and live mail compatibility remain NOT DONE / COULD NOT TEST.'
    exit 0
fi

minimum_kb=${MAILBOX_GATE_MIN_FREE_KB:-5242880}
available_kb=$(df -Pk "$repo_root" | awk 'NR == 2 { print $4 }')
case "$available_kb:$minimum_kb" in
    *[!0-9:]*|:*|*:) printf '%s\n' 'FAIL: unable to read numeric free-space threshold.' >&2; exit 2 ;;
esac
if [ "$available_kb" -lt "$minimum_kb" ]; then
    printf 'COULD NOT TEST: %s KiB free is below the %s KiB mailbox gate threshold; Cargo was not invoked.\n' "$available_kb" "$minimum_kb" >&2
    printf '%s\n' 'Rust verification: NOT DONE.' >&2
    printf '%s\n' 'F4 remains PARTIAL: the bounded protocol path is verified only against a test-only loopback server; production connector/startup, outbound destination policy, full MIME decoding, SMTP, and live mail compatibility remain NOT DONE / COULD NOT TEST.' >&2
    exit 1
fi

cd "$repo_root"
cargo test -p botbook-store mail_rule_is_default_off_encrypted_bound_to_org_and_admin_scoped
cargo test -p botbook-store mail_activation_requires_explicit_cursor_and_worker_secret_is_currently_authorized
cargo test -p botbook-store mail_dispatch_is_atomic_single_owner_idempotent_revision_revocable_digest_bound_and_mail_provenance_safe
cargo test -p botbook-store disable_revokes_ciphertext_and_cursor_receipts_are_bounded_and_idempotent
cargo test -p botbook-store oversize_rejection_hash_size_and_cursor_commit_atomically_and_replay_once
cargo test -p botbook-store parser_receipts_are_metadata_only_atomic_and_idempotent
cargo test -p botbook-store mail_credential_rotation_is_revision_bound_encrypted_and_non_debuggable
cargo test -p botbook-store mail_uidvalidity_reset_is_admin_source_revision_and_epoch_bound
cargo test -p botbook-store mail_receipt_reservation_replays_across_restart_and_finalizes_with_cursor_atomically
cargo test -p botbook-api mailbox_rule_routes_are_admin_only_default_off_and_never_return_credentials
cargo test -p botbook-api mailbox_rule_activation_requires_explicit_cursor_and_admin
cargo test -p botbook-api mail_credential_rotation_is_admin_only_and_write_only
cargo test -p botbook-api mail_rule_cursor_reset_is_admin_revision_and_source_bound
cargo test -p botbook-store migration_22_to_46_restores_route_indexes_and_all_f3_tables
cargo test -p botbook-store f3_lineage_fingerprint_fails_closed_on_sibling_migration_collisions
cargo test -p botbook-drivers io_imap_capability_discovery_uses_scripted_greeting_without_opening_network
cargo test -p botbook-drivers io_imap_fetch_literal_over_limit_errors_before_body_yield
cargo test -p botbook-drivers local_tls_capability_only_accepts_generated_ca_and_closes_socket
cargo test -p botbook-drivers local_tls_rejects_an_untrusted_generated_ca
cargo test -p botbook-drivers local_tls_rejects_a_wrong_dns_hostname
cargo test -p botbook-drivers local_tls_rejects_synthetic_authentication_and_does_not_log_credentials
cargo test -p botbook-drivers cancelling_a_pending_local_tls_session_closes_its_socket
cargo test -p botbook-core mail_parser_accepts_folded_utf8_headers_and_preserves_inert_body
cargo test -p botbook-core mail_parser_rejects_duplicate_security_headers
cargo test -p botbook-core mail_parser_rejects_oversized_header_and_body
cargo test -p botbook-core mail_parser_rejects_multipart_and_attachment_messages
cargo test -p botbook-core mail_parser_rejects_transfer_encodings_and_unknown_charsets
cargo test -p botbook-core mail_parser_rejects_invalid_utf8_and_control_characters
cargo test -p botbook-core mail_parser_rejects_missing_separator_and_malformed_header_lines
cargo test -p botbook-core bounded_raw_mail_fingerprint_binds_exact_bytes_and_rejects_over_cap
cargo test -p botbook-daemon bounded_bytes_rejects_before_appending_over_limit_chunks
cargo test -p botbook-daemon protocol_budget_bounds_single_reads_and_cumulative_handshake_bytes
cargo test -p botbook-daemon parser_failures_map_to_bounded_receipt_categories
cargo test -p botbook-daemon cancel_drops_inflight_transport_future_before_worker_returns
cargo test -p botbook-daemon uid_search_rejects_cursor_replay_duplicates_and_unbounded_batches
cargo test -p botbook-daemon timeout_drops_an_inflight_protocol_operation
cargo test -p botbook-daemon already_stopped_supervisor_exits_without_opening_a_rule_or_transport
cargo test -p botbook-daemon scripted_transport_delivers_one_uid_and_advances_only_after_atomic_commit
cargo test -p botbook-daemon revoked_rule_after_fetch_is_revalidated_before_receipt_write
cargo test -p botbook-daemon malformed_message_is_terminally_rejected_without_creating_a_task
cargo test -p botbook-daemon cancelling_fetch_closes_session_and_preserves_cursor_for_restart
cargo test -p botbook-daemon local_imap_tls_worker_dispatches_mail_to_room
cargo test -p botbook-daemon local_imap_tls_rejects_wrong_certificate_hostname_before_dispatch
cargo test -p botbook-daemon local_imap_worker_cancellation_during_greeting_closes_socket_and_keeps_cursor
cargo test -p botbook-daemon local_imap_auth_rejection_does_not_advance_or_dispatch
cargo test -p botbook-daemon local_imap_uidvalidity_change_fails_before_search_or_dispatch
cargo test -p botbook-daemon local_imap_malformed_select_response_fails_before_search_or_dispatch
cargo test -p botbook-daemon local_imap_malformed_message_is_recorded_without_task_creation
cargo test -p botbook-daemon local_imap_rejects_oversized_fetch_literal_before_receipt_or_dispatch

printf '%s\n' 'PASS: focused mailbox metadata contract selectors completed.'
printf '%s\n' 'Rust verification: focused mailbox selectors passed; workspace checks are recorded separately; full scripts/gate-f4.sh remains required.'
printf '%s\n' 'F4 remains PARTIAL: test-only loopback protocol-to-dispatch coverage is included; no production connector/startup, outbound destination policy, full MIME decoding, SMTP, or live mail compatibility exists.'
