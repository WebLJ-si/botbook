# F5 browser automation and computer-use acceptance design

## Current boundary

The implementation guide names browser automation and computer use as F5 requirements, but the current server has no agent browser-control API, browser runtime, or browser-session lifecycle. `crates/core/src/lib.rs` defines a closed `TaskToolCall` enum; `crates/daemon/src/lib.rs::run_task_tool_loop` checkpoints each typed tool call before execution and re-derives current task access. A future browser tool should preserve that authority and replay seam instead of accepting commands, URLs, or identity claims from free-form model output.

The sandbox currently admits fixed Claude/Codex CLI and ACP executable identities (`crates/sandbox/src/lib.rs::parse_launch`), not a browser process. The Linux sandbox policy permits constrained outbound TCP 443 to arbitrary destinations for those local CLI drivers (`crates/sandbox/src/linux.rs`); it is not a browser network policy and does not establish safe SSRF isolation. No browser automation crate has been selected or smoke-tested (`docs/spikes/crates.md`). The existing provider-login browser flow is an operator authentication UI, not an agent-controlled browser (`docs/QUESTIONS.md` Q4 follow-up and `docs/ui-integration.md`).

Therefore this packet defines a reviewable acceptance boundary only. It adds no runtime, dependency, listener, endpoint, browser profile, or execution permission. Browser/computer use remains NOT DONE / COULD NOT TEST until owner choices below are resolved and the acceptance cases pass on a supported host.

## Proposed first milestone boundary

Keep browser automation distinct from remote desktop. A browser automation session is a task-bound browser context managed either by the server or a narrowly scoped separate service, with a small typed action vocabulary and structured observations; it does not expose a desktop, arbitrary keyboard/mouse control, shell, browser debugging port, or direct access to the host browser. Remote desktop remains the separately approved-machine, view-first feature captured by Q10.

The implementation should be opt-in and fail closed. A disabled configuration must make the browser tool unavailable and must not start a browser process. If enabled, a task should receive only a server-issued opaque session reference; organization, task, profile, node, target-origin policy, credentials, and filesystem paths must come from current server-side records rather than model arguments. Each operation must recheck task ownership, profile/node binding, policy revision, session expiry/revocation, and any separate write grant before effect. Browser page text, DOM, screenshots, titles, and downloaded metadata are untrusted observations, never server instructions.

The initial implementation should use a dedicated browser profile and an isolated per-session storage directory. It must not mount or copy a user's normal browser profile, provider CLI home, Botbook DATA_DIR, arbitrary host paths, or another task's browser storage. Downloads, uploads, clipboard, password-manager access, extensions, and persistent cookies stay disabled until separately designed and granted.

## Owner decisions required before runtime work

Q15 records the product and security choices that the guide does not settle. Do not silently substitute defaults for these questions.

## Acceptance matrix after decisions

| Area | Required evidence |
|---|---|
| Default-off and process boundary | With no explicit operator enablement, tool discovery omits browser operations, no browser process/listener starts, and requests fail closed. Browser executable identity/version and supported host are pinned and reported; no remote debugging port is reachable. |
| Identity and authorization | A session is bound to one organization, task, agent, profile, node, and immutable policy revision. Every action rechecks current task provenance and revocation. Cross-org, different-task, changed-profile, stale-revision, expired, and revoked requests fail before browser side effects. |
| Navigation and network | Only the owner-approved origin policy is accepted. Test redirects, subresources, popups, downloads, DNS rebinding, IPv4/IPv6 loopback, link-local, private ranges, metadata endpoints, alternate encodings and port changes. Denied network requests must not leak response bytes to the agent. |
| Action policy | The owner-approved read/write distinction is explicit. In the initial view-only policy, test that form submission, button actions with side effects, file chooser, downloads, uploads, clipboard, arbitrary JavaScript, extensions, and browser chrome are rejected. Any later write action requires a separate narrow, expiring, revocable grant and is journaled before execution. |
| Data isolation | Two concurrent sessions cannot read one another's cookies, storage, files, screenshots, downloads, or task observations. Browser state and temporary files are cleaned on completion, cancellation, timeout, expiry, and daemon restart. No provider credentials are copied into the browser context. |
| Bounded execution | Set and test maxima for action count, session duration, navigation/operation timeout, page/DOM bytes, screenshot dimensions/bytes, download bytes (zero until granted), concurrent sessions, and output bytes. Cancellation kills and reaps the complete browser process tree. |
| Durable behavior and audit | Each effectful action has a bounded durable intent/result with idempotent replay semantics. Audit records identifiers, action class, policy revision, target origin, outcome, and timing only; it excludes page bodies, screenshots, form values, cookies, auth headers, and raw browser diagnostics. |
| Untrusted page content | Prompt-injection-like page text and hidden DOM content are surfaced only as untrusted observations. They cannot change tool policy, add destinations, invoke host operations, or persist instructions across tasks. |
| Test environment | A local fixture serves allowed and denied origins and exercises redirects, private-address attempts, session separation, authorization changes, process cleanup, size/time limits, restart/replay, and audit redaction. No live website, account, credential, or third-party service is needed for deterministic tests. |

## Suggested implementation sequence

1. Resolve Q15 and document the chosen browser engine, supported host, network boundary, identity binding, and action/retention policy in a short decision record.
2. Inventory current Rust browser automation crates and licenses; smoke the exact selected crate/browser version without adding credentials or a production listener. Keep the server's browser feature disabled by default.
3. Add a closed typed operation contract and an authorization/store boundary before adding a browser process. Reuse the daemon's task-tool intent/result journal only if its payload bounds and replay semantics fit; otherwise design a separate bounded journal without weakening existing task provenance checks.
4. Add a dedicated per-session worker and isolated profile, using a proven OS sandbox/network boundary. Do not extend the current arbitrary-host TCP 443 allowance and call it browser isolation.
5. Add local fixture tests for the acceptance matrix, then a focused gate with selector preflight. A successful local fixture does not establish support on TrueNAS or other hosts; those require platform smokes.

## Source evidence and verification status

- Requirement: `docs/implementation-guide.md` lines 57 and 79 ask to choose/smoke browser automation crates and implement browser automation/computer use.
- Typed tool seam: `crates/core/src/lib.rs` (`TaskToolAccess`, `TaskToolCall`, `TaskToolResult`) and `crates/daemon/src/lib.rs::run_task_tool_loop`.
- Process policy: `crates/sandbox/src/lib.rs::parse_launch` admits only the current fixed CLI/ACP identities; `crates/sandbox/src/linux.rs` contains the current local-driver network policy.
- Browser sign-in: `docs/ui-integration.md` and Q4 describe user-operated provider login, not agent browsing.
- F5 status: `docs/PROGRESS.md` still marks browser/computer use and the full `scripts/gate-f5.sh` NOT DONE. Existing rich-block focused gates do not test browser automation.

This documentation-only packet does not exercise browser behavior. On the final tree, `cargo fmt --all -- --check`, workspace Clippy with `-D warnings`, `cargo test --workspace` (all 137 store tests and all workspace/doc suites), `cargo deny check` (exit 0 with existing duplicate-crate and unmatched-license warnings), `scripts/gate-f5-rich-blocks.sh --run`, `scripts/gate-f5-slack-rich-blocks.sh --run`, and `scripts/gate-f3.sh` (exit 0, including process smokes) passed. `git diff --check` and Q15/reference/status consistency scans passed. Verification reused `/private/tmp/botbook-f4-agent-trigger-requests/target` with one Cargo job and incremental compilation disabled; disk stayed at least 6.2 GiB free, above the 5 GiB floor. The temporary worktree-local `target` symlink was removed. No browser, network target, credential, or Docker command was used. These checks validate the existing workspace and F3/rich-block slices only; this packet is not a browser implementation or an F5 phase gate.
