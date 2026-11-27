#!/bin/sh
set -eu

check_selectors() {
    rg -q 'fn agent_skills_are_admin_scoped_versioned_bounded_and_audited' crates/store/src/skills.rs
    rg -q 'fn task_skill_snapshots_are_creator_scoped_immutable_and_replay_safe' crates/store/src/skills.rs
    rg -q 'async fn agent_skills_require_admin_and_task_snapshots_are_immutable' crates/api/src/skills.rs
    rg -q 'fn migration_22_to_47_restores_route_indexes_and_all_f3_tables_and_skills' crates/store/src/routes.rs
    rg -q 'fn opening_incomplete_schema_47_fails_closed_without_ddl' crates/store/src/lib.rs
    rg -q 'fn durable_dispatch_freezes_room_context_and_completes_with_task_provenance' crates/store/src/collaboration.rs
    rg -q 'fn room_request_and_recipient_task_commit_atomically_and_deduplicate_payload' crates/store/src/bus.rs
    rg -q 'fn mail_dispatch_is_atomic_single_owner_idempotent_revision_revocable_digest_bound_and_mail_provenance_safe' crates/store/src/mail.rs
    echo "PASS: eight agent-skill regression selectors are present"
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
        cargo test -p botbook-store migration_22_to_47_restores_route_indexes_and_all_f3_tables_and_skills
        cargo test -p botbook-store opening_incomplete_schema_47_fails_closed_without_ddl
        cargo test -p botbook-store durable_dispatch_freezes_room_context_and_completes_with_task_provenance
        cargo test -p botbook-store room_request_and_recipient_task_commit_atomically_and_deduplicate_payload
        cargo test -p botbook-store mail_dispatch_is_atomic_single_owner_idempotent_revision_revocable_digest_bound_and_mail_provenance_safe
        ;;
    *)
        echo "Refusing to run Cargo without explicit --run" >&2
        exit 2
        ;;
esac
