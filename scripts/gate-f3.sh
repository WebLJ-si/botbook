#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

# Verify the implementation-guide F3 acceptance with focused tests and process smokes.
cargo test -p botbook-store artifact_is_addressed_verified_bounded_and_audited
cargo test -p botbook-store artifact_corruption_and_ungranted_reads_fail_closed
cargo test -p botbook-api artifact_upload_and_download_are_admin_only_bounded_and_content_addressed
cargo test -p botbook-store durable_dispatch_freezes_room_context_and_completes_with_task_provenance
cargo test -p botbook-store history_idempotency_pagination_and_restart_preserve_provenance
cargo test -p botbook-store concurrent_dispatchers_persist_exactly_one_owner_per_message
cargo test -p botbook-store shared_room_message_has_one_owner_and_only_that_task_is_claimable
cargo test -p botbook-store message_owner_migration_backfills_deterministically_and_retires_only_pending_losers
cargo test -p botbook-store migration_22_to_49_restores_route_indexes_and_all_f3_tables_webhooks_schedules_and_skills
cargo test -p botbook-store f3_lineage_fingerprint_fails_closed_on_sibling_migration_collisions
cargo test -p botbook-store opening_sibling_f3_lineages_fails_before_migration_ddl
cargo test -p botbook-store chat_questions
cargo test -p botbook-store task_question_intent_replays_after_restart_and_expiry_wakes_same_task
cargo test -p botbook-api lead_permissions_are_org_scoped_revisioned_and_revocable
cargo test -p botbook-store lead_create_remove_call_permissions_are_bounded_audited_and_revocable
cargo test -p botbook-api chat_questions_are_authenticated_bounded_and_one_time
cargo test -p botbook-api departments_are_admin_managed_audited_idempotent_and_metadata_only
cargo test -p botbook-store bus::tests
cargo test -p botbook-store typed_task_tools_are_task_scoped_and_stop_bus_ping_pong
cargo test -p botbook-store results::tests::task_results_validate_upsert_by_natural_key_and_freeze_schema
cargo test -p botbook-store results::tests::task_result_submission_requires_an_explicit_agent_schema_assignment
cargo test -p botbook-store results::tests::bus_task_cannot_write_result_after_recipient_grant_is_revoked
cargo test -p botbook-api results::tests::result_schema_routes_require_admin_and_bound_collection_reads
cargo test -p botbook-daemon daemon_mock_task_hands_artifact_to_next_queue_claim_and_persists_response
cargo test -p botbook-daemon task_question_wait_answer_and_restart_resume_the_same_task
cargo test -p botbook-drivers question_tool_has_a_fixed_bounded_schema_and_is_hidden_while_waiting
cargo test -p botbook-store periodic_dispatch_is_bounded_by_hourly_budget_and_survives_restart
cargo test -p botbook-api rooms_filter_group_history_and_human_posts_are_idempotent_without_impersonation

# Run every mandatory format, lint, workspace test, dependency and process check.
sh scripts/check-core.sh

printf '%s\n' 'DONE: F3 shared-room messages have one persisted task owner, and non-owner tasks cannot be claimed or authorized.'
printf '%s\n' 'DONE: Store-level room-scoped bus requests create one recipient task atomically, bound structured JSON, deduplicate by sender task/key, recover delivery after restart, enforce deadlines, and store structured responses. The typed daemon loop durably checkpoints one bounded sender request, lets the sender finish local artifact grants, suspends the same task, wakes it atomically after response/failure/expiry/revocation, and replays the terminal response after restart. Sender-to-recipient forwarding is denied after the one request.'
printf '%s\n' 'PARTIAL: immutable same-room task-pair artifact grants authorize only the exact running recipient task and re-verify SHA-256/size on read. The typed daemon tools publish, grant and read bounded content; direct upload/download API remains admin-only.'
printf '%s\n' 'PARTIAL: fixed typed host tools and an eight-call daemon loop are exercised by a deterministic mock A-to-B-to-A flow. Migration034 stores bounded ordered tool intent/results; active suspension markers prevent claim until terminal bus state; task API/list project waiting_bus; retries reuse idempotent side effects. Server-derived tool access is rechecked on each operation; resumed OpenAI-compatible history replays the saved send plus RequestFinished without offering send_request. CLI/ACP remain text-only and live endpoint compatibility is COULD NOT TEST. Tool artifact bytes are capped at 32 KiB; direct admin artifact API keeps its separate 32 MiB cap.'
printf '%s\n' 'DONE: administrators register fixed primitive-field result schemas and revisioned per-agent schema assignments. The fixed submit_result task tool validates each running task result against the live assignment, retains one submission per task and atomically upserts the organization-local collection by its required string natural key. Schema meaning freezes after first use; schemas and collection reads are admin-only.'
printf '%s\n' 'LIMITATION: this first schema version supports string/integer/number/boolean fields. Nested schema types, deletion/retention policy, and dashboard/UI access are outside the current F3 implementation-guide acceptance.'
printf '%s\n' 'DONE: organization-scoped departments are revisioned, audited admin metadata; membership does not grant access or routing authority.'
printf '%s\n' 'DONE: authenticated room-scoped chat question APIs support bounded boolean and 2–8 choice questions, immutable one-time typed answers, expiry, idempotency, audit and sl/en labels. Collaboration owner task tools can ask one fixed-schema question at a time; durable task/room/token provenance, idempotent tool checkpoint replay, task suspension, authenticated answer wake, expiry wake at queue claim, and same-task restart resume are covered by store/daemon tests. Answers and prompts remain untrusted data.'
printf '%s\n' 'DONE: lead create/remove/call capabilities are admin-granted, revisioned, audited, default-off, bounded to eight child agents and rechecked against current task provenance at each use; revocation and soft removal deny subsequent authority.'
printf '%s\n' 'COULD NOT TEST: native CLI/ACP question-tool reachability and the Docker endpoint smoke require their provider/runtime environments; the deterministic mock and endpoint contract tests ran above.'
printf '%s\n' 'PASS: implementation-guide F3 acceptance selectors and mandatory workspace/process checks completed.'
exit 0
