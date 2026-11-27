# F5 Composio integration boundary and acceptance packet

## Guide scope and existing Botbook boundary

The implementation guide lists an optional Composio integration in F5 (`docs/implementation-guide.md:79`). It does not choose a toolkit, action catalog, connection model, consent owner, credential custody, network destination, or failure/revocation behavior. On this branch there is no Composio SDK/dependency, connection model, API route, task tool, worker, credential, or outbound call path; the only direct source mention is the guide and the UI handoff's NOT IMPLEMENTED row.

Existing Botbook patterns offer useful constraints, not an already-authorized Composio integration:

- The fixed task-tool contract in `crates/core/src/lib.rs` and `crates/daemon/src/lib.rs::run_task_tool_loop` accepts a closed typed operation set, checkpoints each task tool call, and rechecks task access through the organization store. It has no generic arbitrary external-action operation.
- OpenAI-compatible endpoint credentials (`crates/store/src/endpoints.rs`, `docs/endpoints.md`) are owner-bound to a profile, encrypted at rest, hidden from read APIs, represented as a redacted `Secret`, revisioned, and rechecked before execution. API-key use has a separate explicit opt-in. Those rules describe that endpoint feature; they do not establish a correct OAuth/connection-token vault or Composio credential model.
- The fixed endpoint client uses explicit HTTPS/local-origin validation, bounded deadlines and bodies, and disables redirects, system proxies, automatic retries, and decompression (`docs/endpoints.md`). These are relevant egress patterns, not proof that the Composio transport is configured.
- Current task provenance and human/profile ownership are server-derived. A model-provided organization, account, profile, user, toolkit, action name, or grant must never become authority.

A separate pushed branch, `codex/f5-composio-operation-policy` at `be2391a`, contains a non-executable core policy placeholder: three illustrative action IDs, strict bounded argument DTOs, disabled-by-default/revision/expiry/task-provenance checks, and identifier-only audit projection. Its own report says it has no consent API/persistence, Composio connection/credential, network, SDK, or external action execution. The placeholder action names are not verified Composio actions. That sibling code is not an ancestor of this branch and this packet does not claim it is integrated or sufficient.

## Proposed least-privilege contract (not yet approved)

Keep Composio disabled by default. A future implementation should require distinct explicit grants rather than treating a profile, agent, or task as proof of external-account consent:

1. **Operator enablement:** an owner/admin enables the feature for one organization and configures only a reviewed Composio service origin/connection mode. No model/user supplied base URL, toolkit, or arbitrary URL is accepted.
2. **Connection consent:** the account owner explicitly connects an individual or approved organization account. Bind the connection to an organization and a chosen account/profile identity; do not copy provider credentials from a CLI profile, host, browser, or another tenant.
3. **Action policy:** an administrator selects a versioned fixed toolkit/action catalog and exact strict argument schema. Each action is classified read-only or externally effectful; any effectful action needs its own explicit approval rule. Unknown actions, extra fields, generic execute/send operations, deletes, purchases, and money movement are denied until individually reviewed.
4. **Task authority:** immediately before every action, derive current organization, task, agent, profile, account connection, actor consent, and policy revision from trusted store state. Bind the call to one task and recheck expiry/revocation/revision; never accept those IDs or permission claims from tool arguments.
5. **Secret and transport boundary:** use a secret type that redacts on formatting and cannot be serialized/read through ordinary APIs. Encrypt at rest with tenant/account-bound associated data, keep credentials out of prompt, task/tool journal, audit, errors, and logs, and restrict network egress to the explicitly configured HTTPS service origin with bounded TLS-verified requests/responses. Exact storage/key lifecycle and origin are owner decisions.
6. **Audit and revocation:** record only actor/organization/task/agent/connection/action/policy-revision identifiers, outcome class, timestamps, and a bounded correlation ID. Exclude arguments, prompts, external response bodies and secrets. Revocation blocks new actions immediately; define how an in-flight request is handled and how ambiguous external side effects become visible rather than silently retried.
7. **Untrusted results:** treat all external records, names, descriptions and action responses as untrusted data. Validate/bound them before returning to the model; they cannot modify policy, add destinations, call other server operations, or be executed as code.

This is a reference proposal for owner review, not an implemented default. In particular, the project has not chosen whether credentials are user-owned OAuth connections or a separately managed service identity, or whether any write action can be enabled.

## Owner decisions (Q17)

Before designing an executable adapter, decide:

- **Service mode and data processing:** Composio-hosted versus self-hosted/other approved connection mode; which organization/account owns the connection; what data leaves Botbook, where it is processed, and which fixed HTTPS origins are permitted.
- **Toolkit and exact actions:** toolkit names, action/version IDs, schemas, data sensitivity, read/write classification, max argument/result sizes, and which external writes (if any) are allowed. The sibling policy Q12 already asks for an exact catalog; do not substitute its three illustrative placeholders.
- **Consent and scope:** who may enable the integration and connect an account; whether permission is scoped to org, human account, profile, agent, task, toolkit, or individual action; expiry, approval-at-call, role changes, and re-consent after policy revision.
- **Credential lifecycle:** OAuth versus API-key flow; custody and encryption-key source; per-user versus service account; ownership transfer; rotation/revocation; provider-side disconnect; backup/deletion; and whether Botbook may retain any refresh credential. No credentials were supplied or accessed for this packet.
- **External effects and uncertainty:** which writes require per-call human approval; whether an action is idempotent; how to handle timeout/lost response after a possible external effect; whether to stop for operator resolution instead of retrying; and how revocation treats in-flight calls.
- **Audit, output, and retention:** exact safe audit fields; retention/deletion of action input/result and external records; whether results may enter task history/artifacts/structured collections; and who can read them.
- **Budgets and operation:** per-org/profile/action rate, concurrency, call/time/data budgets, manual versus task-driven invocation, and behavior when the connection, consent, or provider capability is unavailable.

## Acceptance matrix after decisions

| Area | Required evidence |
|---|---|
| Default-off | Fresh organization and missing/invalid configuration make no Composio connection or network request; agent tool discovery omits every integration action. Disabled/revoked configuration fails before transport. |
| Fixed catalog and schemas | A deterministic fake service proves only owner-approved versioned actions serialize. Unknown toolkit/action, generic operation names, extra fields, malformed/unbounded arguments, or changed schemas are denied before a request. |
| Scope and consent | Test wrong organization/account/profile/agent/task, missing consent, wrong action scope, stale policy revision, expiry, user/role change, and revocation. Every denial produces zero fake external requests. Consent-write routes, if later chosen, must derive the grantor from current authenticated owner/admin identity and audit transactionally. |
| Credential isolation | Synthetic credentials never appear in API reads, `Debug`, serialization, prompts/tool observations, logs, audit, errors, or cross-tenant/profile fixtures. Rotation/revocation and encrypted-at-rest behavior are tested under the chosen key lifecycle. No real credentials are required for deterministic tests. |
| Egress and bounds | Fake/loopback fixture verifies exact configured HTTPS origin, TLS validation, redirect/proxy behavior, timeouts, request/response size, content type, decompression, concurrency, and no caller-selected destination. No provider request occurs for denied input. |
| External side effects | Fake tests cover success, rejection, timeout before send, ambiguous timeout after send, duplicate invocation, restart, and in-flight revoke. No automatic retry can duplicate an uncertain effect unless the chosen provider action has a proven idempotency key and the test covers it. |
| Audit and privacy | Audit contains only owner-approved identifiers/outcome metadata. Test sentinels in arguments, prompts, response bodies, tokens and secrets are absent from audit/log/error output; audit failure prevents or clearly records the external action according to the chosen transaction boundary. |
| Result handling | External response is size/schema validated and labeled untrusted before the task sees it. It cannot select new actions, destinations, tenant/account identity, or host operations. Retention and artifact/collection publication follow the owner's decision. |
| Live compatibility | A local deterministic fake is the baseline. Real Composio account consent, provider action semantics, provider-side revoke timing, and live response behavior remain COULD NOT TEST until explicitly configured and separately authorized. |

## Implementation sequence after decisions

1. Reconcile this packet with the prior non-executable policy branch and the owner's final action/connection choices; select no dependency until the exact integration mode is known.
2. Review SDK/API versions, maintenance, licenses and data handling; prove the minimal connection and one harmless read action with a synthetic local fixture first.
3. Implement secret/connection persistence and admin/user consent only for the chosen scope; derive all principals and task/account bindings from current store rows.
4. Add the adapter behind a fixed allowlist, default-off configuration, exact egress target, bounded transport, durable uncertainty handling, redacted audit, and mock no-request-on-deny tests.
5. Add the focused gate and mandatory workspace checks. Keep Composio and full F5 marked NOT DONE until the live consent/runtime prerequisites and F5 umbrella gate are verified.

## Status and references

- F5 requirement: `docs/implementation-guide.md:79`; the UI build handoff marks Composio not implemented.
- Existing Botbook code: the fixed task-tool seam, owner-bound encrypted OpenAI endpoint config, task/profile identity, and audited store patterns described above; none is a Composio integration.
- Sibling placeholder only: `codex/f5-composio-operation-policy` (`be2391a`), with its own Q12 and `docs/spikes/f5-composio-action-policy.md`; not integrated into this branch.
- Phase status: `docs/PROGRESS.md` continues to mark Composio and `scripts/gate-f5.sh` NOT DONE. This packet adds no code, secret, connection, network request, migration, or runtime authority.
- Reference guidance consulted: Obsidian AI vault `Reference/authentication-and-authorization.md` (server-side live per-resource authorization, tenant filters, least privilege, explicit service-account policy) and `Reference/background-jobs-and-outbox.md` (bounded retries/concurrency, idempotency, and crash/replay acceptance). These are design references, not Botbook test evidence.

On the final documentation tree, `cargo fmt --all -- --check`, workspace Clippy with `-D warnings`, `cargo test --workspace` (all 137 store tests and all workspace/doc suites), and `cargo deny check` passed; cargo-deny emitted the existing duplicate-crate and unmatched-license warnings. The inherited rich-block contract gate and Slack serializer gate passed, as did `scripts/gate-f3.sh` (exit 0 including process smokes). `git diff --check` and source/Q17 cross-reference scans passed. Verification reused `/private/tmp/botbook-f4-agent-trigger-requests/target`, one Cargo job and incremental compilation disabled; free space stayed at least 6.0 GiB, above the 5 GiB stop floor. The temporary worktree-local target symlink was removed. No Composio SDK, credential store, network API, model, browser, Docker, task data, or migration was used. These checks verify the existing workspace/inherited gates only; this packet is not an executable Composio adapter or an F5 phase gate. The separate Composio policy sibling's own focused gate was previously verified on that branch and was not rerun from this docs-only branch.
