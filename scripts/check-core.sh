#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
# The smoke scripts run the binaries in ./target/debug, so the build must land there.
unset CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR
cargo fmt --all -- --check
node scripts/test-web-app.cjs
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
cargo build --workspace
python3 scripts/smoke-core.py
python3 scripts/smoke-mfa.py
python3 scripts/smoke-wizard.py
python3 scripts/smoke-collaboration.py
python3 scripts/smoke-organization-bridges.py
python3 scripts/smoke-endpoints.py
python3 scripts/smoke-quota-fallback.py
python3 scripts/smoke-diagnostics.py
