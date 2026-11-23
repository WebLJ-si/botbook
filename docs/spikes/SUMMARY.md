# Spike summary
| Spike | Verdict | Consequence |
|---|---|---|
| S1 Claude | PARTIAL | help/status checked; independent login and live protocol tests pending |
| S2 Codex | PARTIAL | schemas generated; real approvals/rate limits pending |
| S3 sandbox | COULD NOT TEST | no Docker daemon; real execution fails closed |
| S4 containers | COULD NOT TEST | no Docker daemon; module off |
| S5 fork/rewrite | PARTIAL | new Rust implementation; upstream build not measured |
| S6 crates | PARTIAL | core tested; extensions not yet evaluated |
| S7 SQLite | PARTIAL | functional correctness tested; scale/stress pending |
| GPU | COULD NOT TEST | Linux/GPU hardware and documentation review pending |

Architecture: small Rust workspace; per-organization SQLite WAL; atomic audit/queue/events; scoped hashed tokens; CLI-local setup; mock-only initial worker. No web UI. This table is not a claim that every spike requirement is complete.
