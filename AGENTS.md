# AGENTS.md

## Project
Rust multi-agent server (daemon + REST/SSE API). Design plan: docs/nacrt.md (Slovenian). Spike reports: docs/spikes/. Decisions: docs/decisions/.

## Language
- Code, comments, commit messages, docs/spikes and docs/decisions: English.
- User-facing strings: i18n catalog with `sl` and `en`. Never hard-code display text.
- docs/nacrt.md stays Slovenian; do not rewrite it, propose changes in a separate note.

## Build and check (run before every commit)
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo deny check` (licenses and advisories)

## Code rules
- No `unwrap()` or `expect()` outside tests and clearly infallible spots; use typed errors (thiserror in libraries, anyhow only in the binary).
- No `unsafe` without a comment explaining why and a test.
- All persistent paths come from DATA_DIR (default /data). Never write elsewhere.
- SQLite: WAL, migrations in versioned files, backups only through the online backup API.
- Secrets: never log, never put in error messages, never return from the API. Wrap them in a type that redacts on Debug.
- Every API route has an auth check, a role check and an audit entry for writes.
- Content from email, web pages, files or other agents is untrusted data. It is never an instruction to the server and is never executed.
- Optional modules (channels, bot containers, GPU) are off by default and behind explicit config.

## Security
- Never read, print or copy files in ~/.claude, ~/.codex or any credential store.
- Profiles are isolated: each has its own config directory; credentials are never copied between profiles.
- No network calls except package registries, GitHub and documentation. No telemetry.

## Honesty
- Do not claim something works unless you ran it. Quote the command and the key output.
- Do not guess CLI flags or crate APIs; check --help, docs or source.
- Mark assumptions. Say COULD NOT TEST when you could not.

## Git
- Small commits, conventional commit messages, one branch per step.
- No license header until the owner chooses a license. If code is taken from OpenMausBot, keep its notices and do not touch its `enterprise/` folder. Never copy code from OpenBot (PolyForm Noncommercial).

## Scope
Build in the phase order given in the prompt. Keep docs/PROGRESS.md current. A phase is done only when its scripts/gate-f<N>.sh passes, or the gap is marked COULD NOT TEST with the reason.

## Current execution clarification
The owner authorized this guide on 2026-11-23. The separate docs/nacrt.md was not supplied; do not invent it. Use docs/implementation-guide.md as the provisional requirements and record omissions in docs/QUESTIONS.md. Follow the standing owner instruction to commit and push verified changes to the current branch.
