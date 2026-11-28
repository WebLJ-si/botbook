#!/bin/sh
set -eu

check_selectors() {
    grep -Fq 'fn agent_skills_are_admin_scoped_versioned_bounded_and_audited' crates/store/src/skills.rs
    grep -Fq 'fn task_skill_snapshots_are_creator_scoped_immutable_and_replay_safe' crates/store/src/skills.rs
    grep -Fq 'async fn agent_skills_require_admin_and_task_snapshots_are_immutable' crates/api/src/skills.rs
    grep -Fq 'fn migration_22_to_50_restores_route_indexes_and_all_f3_tables_webhooks_schedules_and_skills' crates/store/src/routes.rs
    grep -Fq 'fn opening_incomplete_schema_47_fails_closed_without_ddl' crates/store/src/lib.rs
    grep -Fq 'fn opening_incomplete_schema_48_fails_closed_without_ddl' crates/store/src/lib.rs
    grep -Fq 'fn durable_dispatch_freezes_room_context_and_completes_with_task_provenance' crates/store/src/collaboration.rs
    grep -Fq 'fn room_request_and_recipient_task_commit_atomically_and_deduplicate_payload' crates/store/src/bus.rs
    grep -Fq 'fn mail_dispatch_is_atomic_single_owner_idempotent_revision_revocable_digest_bound_and_mail_provenance_safe' crates/store/src/mail.rs
    echo "PASS: nine agent-skill and migration-lineage regression selectors are present"
}

case "${1:-}" in
    --help)
        echo "Usage: scripts/gate-f4-agent-skills.sh --check-selectors | --run"
        ;;
    --check-selectors)
        check_selectors
        ;;
    --run)
        check_selectors
        cargo test -p botbook-store agent_skills_are_admin_scoped_versioned_bounded_and_audited
        cargo test -p botbook-store task_skill_snapshots_are_creator_scoped_immutable_and_replay_safe
        cargo test -p botbook-api agent_skills_require_admin_and_task_snapshots_are_immutable
        cargo test -p botbook-store migration_22_to_50_restores_route_indexes_and_all_f3_tables_webhooks_schedules_and_skills
        cargo test -p botbook-store opening_incomplete_schema_47_fails_closed_without_ddl
        cargo test -p botbook-store opening_incomplete_schema_48_fails_closed_without_ddl
        cargo test -p botbook-store durable_dispatch_freezes_room_context_and_completes_with_task_provenance
        cargo test -p botbook-store room_request_and_recipient_task_commit_atomically_and_deduplicate_payload
        cargo test -p botbook-store mail_dispatch_is_atomic_single_owner_idempotent_revision_revocable_digest_bound_and_mail_provenance_safe
        ;;
    *)
        echo "Refusing to run Cargo without explicit --run" >&2
        exit 2
        ;;
esac
