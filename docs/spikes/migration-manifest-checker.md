# Migration manifest checker

`scripts/check-migration-manifest.py` is a read-only preflight for planning migrations across explicitly named checkouts. It does not rename files, edit a checkout, access a database, establish deployed database lineage, or decide the product's final migration order.

## Input format

Pass each checkout as a distinct `--checkout LABEL=PATH` and a JSON manifest. The manifest declares the known common `base_version` and every inventoried migration after that base, in the proposed order (leaving one out is a blocking finding):

```json
{
  "base_version": 39,
  "migrations": [
    {"version": 40, "checkout": "schedules", "file": "crates/store/migrations/040-scheduled-agent-tasks.sql"},
    {"version": 41, "checkout": "webhooks", "file": "crates/store/migrations/041-inbound-webhooks.sql"}
  ]
}
```

This is a format example only; it does not endorse that order or assert those paths exist. For example, invoke the checker with `python3 scripts/check-migration-manifest.py --checkout schedules=/path/to/schedules --checkout webhooks=/path/to/webhooks --manifest /path/to/proposed-order.json`. Every manifest entry must point to an inventoried SQL migration under that checkout's `crates/store/migrations/` directory.

## Checks and limits

The checker compares numeric filename prefixes with exactly one SQL `PRAGMA user_version`, validates that proposed versions form a contiguous sequence from `base_version + 1`, and reports divergent duplicate prefixes among the supplied checkouts. Identical copies of a migration are treated as the same content. A divergent prefix at or below the declared base is reported as historical context; a divergent prefix above the base is an error. Missing files, malformed manifests, prefix/PRAGMA mismatches, duplicate proposed versions and sequence gaps fail closed. Diagnostics and input sizes are bounded. `--self-test` exercises an in-memory valid order, a conflicting prefix, a PRAGMA mismatch and a gap without reading checkouts.

The `base_version` and manifest are supplied by the operator; this tool cannot verify that they represent all branches, a released lineage, or any private/deployed database. A passing result is only agreement between the explicit Git checkout inputs and the proposed manifest. Keep unknown deployed database history as an explicit operator question and do not use this preflight as permission to auto-convert or rebuild a database.

## F5 status and verification boundary

The current F5 node-certificate worktree's `040-approved-node-certificates.sql` and `SCHEMA_VERSION=40` are **provisional branch-local state**; the checker does not choose their final number. No live mTLS node listener/client or remote-node transport exists, and no gate in this slice proves network enforcement. `scripts/gate-f5-node-certificates.sh` is a metadata-only focused sub-gate; `scripts/gate-f5.sh` does not yet exist.

Before publishing an integrated slice, run the exact workspace quality commands `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo deny check`; then run `sh scripts/gate-f3.sh`, `sh scripts/gate-f5-node-certificates.sh`, and the future `sh scripts/gate-f5.sh`. Current blockers are unresolved migration order, unknown operator/database lineage for branch-opened databases, less than the 5 GiB Cargo guard, absent mTLS transport, and no full F5 phase gate. These checks were not run for the checker snapshot.
