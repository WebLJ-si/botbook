# S6 — Crates (PARTIAL)
Commands: `cargo info axum`; `cargo info rusqlite`; `cargo info argon2@0.5.3`; `cargo info utoipa`; `cargo info thiserror`; `cargo info sha2`; `cargo info uuid`; `cargo test --workspace`; `cargo deny check`.
Chosen core: rusqlite 0.43.0 (native bundled SQLite + backup), argon2 0.5.3, sha2 0.11.1, thiserror 2.0.21, uuid 1.29.3. Actual resolution is pinned in Cargo.lock.
HTTP candidates verified as real: axum 0.8.9, utoipa 6.0.0. API smoke test pending integration.
argon2 0.5.3 is intentionally selected with its documented password-hash API; do not assume the 0.6 API is identical.
Verdict: PARTIAL. Password/store crates compiled and tested. Third-party license/advisory scan is mandatory; initial local-license issue addressed by decision 003.
NOT DONE: WebAuthn, IMAP, SMTP, Telegram/Discord/Slack and browser crate smoke tests. Their names/APIs are not presumed validated.
Offline references read: Rust Book ch14-03-cargo-workspaces.md; SQLite Docs/backup.md; Python 3.15 pathlib.md and subprocess.md for probe scripts.

Later evidence (2026-11-23): reqwest 0.13.5 reference transport compiled and tested with local HTTP fixtures; totp-rs 6.0.0 TOTP and chacha20poly1305 0.10.1 AEAD tested for RFC/replay/concurrency/tamper behavior. Telegram now has daemon ingest/delivery integration, tested through fake transports and loopback HTTP fixtures; real-account behavior remains unverified. TLS root-certificate data license is retained in third-party-notices with a scoped cargo-deny exception.
