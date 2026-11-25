#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

# Exercise existing F3 building blocks without claiming that they meet the full gate.
cargo test -p botbook-store artifact_is_addressed_verified_bounded_and_audited
cargo test -p botbook-store artifact_corruption_and_ungranted_reads_fail_closed
cargo test -p botbook-api artifact_upload_and_download_are_admin_only_bounded_and_content_addressed
cargo test -p botbook-store durable_dispatch_freezes_room_context_and_completes_with_task_provenance
cargo test -p botbook-store history_idempotency_pagination_and_restart_preserve_provenance
cargo test -p botbook-store concurrent_dispatchers_persist_exactly_one_owner_per_message
cargo test -p botbook-store shared_room_message_has_one_owner_and_only_that_task_is_claimable
cargo test -p botbook-store message_owner_migration_backfills_deterministically_and_retires_only_pending_losers
cargo test -p botbook-store migration_22_to_31_restores_route_attempt_indexes_and_new_task_columns
cargo test -p botbook-store bus::tests
cargo test -p botbook-store periodic_dispatch_is_bounded_by_hourly_budget_and_survives_restart
cargo test -p botbook-api rooms_filter_group_history_and_human_posts_are_idempotent_without_impersonation

# Run every mandatory format, lint, workspace test, dependency and process check.
sh scripts/check-core.sh

printf '%s\n' 'DONE: F3 shared-room messages have one persisted task owner, and non-owner tasks cannot be claimed or authorized.'
printf '%s\n' 'PARTIAL: Store-level room-scoped bus requests create one recipient task atomically, bound structured JSON, deduplicate by sender task/key, recover delivery after restart, enforce deadlines, and store structured responses. Deadlines reject pending work and late responses but do not interrupt an already-running task. Agent-facing send/poll tools and a full request/response conversation loop remain NOT DONE.'
printf '%s\n' 'PARTIAL: administrator-only bounded artifact upload/download API passes its content-addressing test; recipient ACL, task attachment, and actual agent-to-agent byte transfer/checksum acceptance remain NOT DONE.'
printf '%s\n' 'NOT DONE: structured task results, delegation permissions/departments, chat questions/buttons, schema-backed collections/natural-key upserts, and ping-pong loop prevention are not implemented.'
printf '%s\n' 'NOT DONE: internal F3 requirements remain; this gate intentionally exits nonzero until they are implemented and verified.'
exit 1
