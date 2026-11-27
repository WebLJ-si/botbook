#!/usr/bin/env python3
"""Check only this branch's provisional migration/schema/reset wiring; no DB or Cargo access."""
import argparse
import re
import sys
from pathlib import Path


EXPECTED_VERSION = 41
CERTIFICATE_MIGRATION_VERSION = 40
MIGRATION_NAME = "041-remote-artifact-handoff.sql"
CERTIFICATE_MIGRATION_NAME = "040-approved-node-certificates.sql"
RESET_SELECTOR = "migration_22_to_41_restores_route_indexes_and_all_f3_f5_tables"


def mismatches(values: dict[str, object]) -> list[str]:
    expected: dict[str, object] = {
        "migration_filename_version": EXPECTED_VERSION,
        "migration_pragma_version": EXPECTED_VERSION,
        "certificate_migration_filename_version": CERTIFICATE_MIGRATION_VERSION,
        "certificate_migration_pragma_version": CERTIFICATE_MIGRATION_VERSION,
        "store_schema_version": EXPECTED_VERSION,
        "loader_threshold": EXPECTED_VERSION,
        "loader_includes_named_migration": True,
        "current_schema_uses_lineage_guard": True,
        "version40_guard_fingerprints_pin_table": True,
        "version41_guard_fingerprints_remote_artifact_tables": True,
        "reset_selector_in_test": True,
        "reset_selector_in_f3_gate": True,
        "reset_fixture_drops_pin_table_and_index": True,
        "reset_fixture_drops_remote_artifact_tables": True,
        "reset_fixture_asserts_pin_table": True,
        "docs_mark_schema41_provisional": True,
    }
    return [key for key, value in expected.items() if values.get(key) != value]


def inspect(root: Path) -> dict[str, object]:
    migration = root / "crates/store/migrations" / MIGRATION_NAME
    certificate_migration = root / "crates/store/migrations" / CERTIFICATE_MIGRATION_NAME
    store_path = root / "crates/store/src/lib.rs"
    routes_path = root / "crates/store/src/routes.rs"
    gate_path = root / "scripts/gate-f3.sh"
    docs_path = root / "docs/spikes/f5-node-certificate-fingerprint.md"
    try:
        migration_sql = migration.read_text()
        certificate_sql = certificate_migration.read_text()
        store = store_path.read_text()
        routes = routes_path.read_text()
        gate = gate_path.read_text()
        docs = docs_path.read_text()
    except OSError as error:
        raise SystemExit(f"cannot inspect branch-local migration inputs: {error}") from error

    filename_match = re.match(r"^(\d+)-", migration.name)
    pragma_match = re.search(r"PRAGMA\s+user_version\s*=\s*(\d+)", migration_sql, re.I)
    certificate_filename_match = re.match(r"^(\d+)-", certificate_migration.name)
    certificate_pragma_match = re.search(
        r"PRAGMA\s+user_version\s*=\s*(\d+)", certificate_sql, re.I
    )
    schema_match = re.search(r"const\s+SCHEMA_VERSION:\s*i64\s*=\s*(\d+)\s*;", store)
    loader = re.search(
        rf"if current < {EXPECTED_VERSION}\s*\{{.*?include_str!\(.*?"
        + re.escape(MIGRATION_NAME),
        store,
        re.S,
    )
    return {
        "migration_filename_version": int(filename_match.group(1)) if filename_match else None,
        "migration_pragma_version": int(pragma_match.group(1)) if pragma_match else None,
        "certificate_migration_filename_version": int(
            certificate_filename_match.group(1)
        ) if certificate_filename_match else None,
        "certificate_migration_pragma_version": (
            int(certificate_pragma_match.group(1)) if certificate_pragma_match else None
        ),
        "store_schema_version": int(schema_match.group(1)) if schema_match else None,
        "loader_threshold": EXPECTED_VERSION if loader else None,
        "loader_includes_named_migration": loader is not None,
        "current_schema_uses_lineage_guard": bool(
            re.search(
                r"if version == SCHEMA_VERSION\s*\{\s*validate_migration_lineage\(&conn, version\)",
                store,
            )
        ),
        "version40_guard_fingerprints_pin_table": bool(
            re.search(r"40\s*=>\s*\{.*?approved_node_certificates", store, re.S)
            and "approved_node_certificates_state" in store
        ),
        "version41_guard_fingerprints_remote_artifact_tables": bool(
            re.search(r"41\s*=>\s*\{.*?remote_artifact_grants", store, re.S)
            and "remote_artifact_receipts" in store
        ),
        "reset_selector_in_test": RESET_SELECTOR in routes,
        "reset_selector_in_f3_gate": RESET_SELECTOR in gate,
        "reset_fixture_drops_pin_table_and_index": (
            "DROP INDEX approved_node_certificates_state; DROP TABLE approved_node_certificates;"
            in routes
        ),
        "reset_fixture_drops_remote_artifact_tables": (
            "DROP TABLE remote_artifact_receipts; DROP INDEX remote_artifact_grants_destination; DROP TABLE remote_artifact_grants;"
            in routes
        ),
        "reset_fixture_asserts_pin_table": (
            "name='approved_node_certificates'" in routes
            and "assert_eq!(node_certificate_tables, 1)" in routes
        ),
        "docs_mark_schema41_provisional": (
            "SCHEMA_VERSION=41" in docs
            and "neither migration is globally integrated" in docs
            and "final number is unresolved" in docs
        ),
    }


def self_test() -> None:
    valid: dict[str, object] = {
        "migration_filename_version": 41,
        "migration_pragma_version": 41,
        "certificate_migration_filename_version": 40,
        "certificate_migration_pragma_version": 40,
        "store_schema_version": 41,
        "loader_threshold": 41,
        "loader_includes_named_migration": True,
        "current_schema_uses_lineage_guard": True,
        "version40_guard_fingerprints_pin_table": True,
        "version41_guard_fingerprints_remote_artifact_tables": True,
        "reset_selector_in_test": True,
        "reset_selector_in_f3_gate": True,
        "reset_fixture_drops_pin_table_and_index": True,
        "reset_fixture_drops_remote_artifact_tables": True,
        "reset_fixture_asserts_pin_table": True,
        "docs_mark_schema41_provisional": True,
    }
    if mismatches(valid):
        raise SystemExit("internal migration-lineage self-test rejected its valid fixture")
    for key in valid:
        broken = valid.copy()
        if isinstance(broken[key], bool):
            broken[key] = not broken[key]
        else:
            broken[key] = EXPECTED_VERSION + 1
        if key not in mismatches(broken):
            raise SystemExit(f"internal migration-lineage self-test missed mismatch: {key}")
    print("PASS: synthetic version/loader/guard/reset/disclaimer mismatches are rejected.")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true", help="exercise synthetic mismatch cases only")
    args = parser.parse_args()
    if args.self_test:
        self_test()
        return 0
    root = Path(__file__).resolve().parent.parent
    actual = inspect(root)
    errors = mismatches(actual)
    if errors:
        for name in errors:
            print(f"MIGRATION LINEAGE MISMATCH: {name}", file=sys.stderr)
        return 1
    print(
        "PASS: provisional migration041/schema41 filename, PRAGMA, loader, guard, reset selector/fixture and docs agree. "
        "Sibling/final integration is unchecked."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
