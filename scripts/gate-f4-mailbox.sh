#!/bin/sh
set -eu

usage() {
    cat <<'EOF'
Usage: scripts/gate-f4-mailbox.sh [--help | --check-only]

Run focused Rust tests for the default-off mailbox rule metadata contract,
in-memory io-imap protocol bounds, and a local generated-CA TLS handshake
fixture. The TLS fixture binds only to loopback, uses synthetic credentials,
and does not FETCH, persist mailbox data, or dispatch tasks. This is not the F4
phase gate and does not verify an IMAP poller, MIME parsing, mail-to-task
production polling/fetch orchestration, SMTP, or live mailbox compatibility.

Options:
  --help        Show this help without invoking Cargo.
  --check-only  Verify the twenty-nine expected Rust test selectors without invoking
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
    || ! check_selector crates/store/src/routes.rs migration_22_to_43_restores_route_indexes_and_all_f3_tables \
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
    || ! check_selector crates/core/src/mail.rs mail_parser_rejects_missing_separator_and_malformed_header_lines; then
    printf '%s\n' 'FAIL: mailbox selector preflight; Cargo was not invoked.' >&2
    printf '%s\n' 'Rust verification: NOT DONE.' >&2
    exit 1
fi

if [ "$check_only" -eq 1 ]; then
    printf '%s\n' 'PASS: all twenty-nine mailbox activation, dispatch, reservation, migration-lineage, io-imap, TLS, and bounded-parser selectors are present.'
    printf '%s\n' 'Rust verification: NOT DONE (selector presence only; Cargo was not invoked).'
    printf '%s\n' 'F4 mail intake remains NOT DONE: no production IMAP poller/fetch orchestration, full MIME decoding, SMTP, or end-to-end local test-server delivery.'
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
    printf '%s\n' 'F4 mail intake remains NOT DONE: no production IMAP poller/fetch orchestration, full MIME decoding, SMTP, or end-to-end local test-server delivery.' >&2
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
cargo test -p botbook-store migration_22_to_43_restores_route_indexes_and_all_f3_tables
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

printf '%s\n' 'PASS: focused mailbox metadata contract selectors completed.'
printf '%s\n' 'Rust verification: focused mailbox selectors passed; workspace checks are recorded separately; full scripts/gate-f4.sh remains required.'
printf '%s\n' 'F4 remains PARTIAL: atomic store dispatch is covered; no production poller, full MIME decoding, SMTP, or local end-to-end FETCH-to-task server test exists.'
