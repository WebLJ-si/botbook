# F5 Composio action policy contract

Status: non-executable implementation slice verified on 2026-11-27. Focused
core tests (5/5), workspace fmt, workspace Clippy, workspace tests/doc tests,
`cargo deny check`, this slice gate, and the F3 gate passed. No Composio SDK,
credentials, API route, persistence, network call, or external action execution
is included. The optional Composio integration remains NOT DONE / COULD NOT TEST;
the full F5 gate does not exist yet.

## Contract in this slice

`crates/core/src/composio.rs` defines a closed operation enum (`search_records`,
`read_record`, and `create_draft`) with exact argument variants, byte limits,
and unknown-field rejection. It has no send, delete, payment, or arbitrary
operation-name variant. The generic catalog is a safe placeholder, not a claim
that these identifiers map to a selected Composio toolkit. The operator must
choose the real toolkit/action catalog before an adapter is designed.

Policy is disabled by default. An authorization decision requires a current
consent record for the exact organization and agent, matching policy revision,
unexpired consent, an allowed fixed operation, bounded arguments, and a running
task whose current organization and agent provenance match that policy. The
pure evaluator does not fetch task state: any future call site must derive
`ComposioTaskProvenance` from the live organization-local store for every call,
never from tool arguments. A future consent write route must authenticate the
caller, enforce owner/admin role, derive `granted_by` from that identity, audit
the revision change, and fail closed on revoke/revision mismatch.

The audit projection contains only organization, task, agent, consent, action,
and policy-revision identifiers. It deliberately excludes argument values,
prompts, responses, and credentials. The bounded argument DTO may contain
untrusted caller text; it is not safe to log or treat as instructions.

## Remaining decisions and acceptance

- Choose actual toolkit/action identifiers, argument schemas, and which actions
  may cause external writes. Keep send/delete/payment actions out until separately
  approved with explicit risk controls.
- Choose where external account authorization lives and how credentials are
  isolated, rotated, revoked, and prevented from crossing organizations or
  agent profiles. Do not put API keys in policy DTOs or task context.
- Decide whether admin consent is organization-agent, profile, or action scoped;
  this slice binds it to organization+agent+fixed action set and a revision.
- Future tests must prove current task/org/agent provenance is fetched on every
  invocation; default deny; admin-only consent writes; stale revision and expiry
  denial; revocation before execution; strict operation/argument rejection;
  audit rollback; restart persistence; and no secrets/content in logs or audit.
- A future adapter test must use a deterministic fake transport and verify that
  deny/revoke prevents any external request. No live provider or credential test
  is claimed here.

`sh scripts/gate-f5-composio-policy.sh --check-only` checks that focused Rust
test selectors exist without running Cargo. `--run` runs only those core tests;
it is not the F5 phase gate. The required workspace fmt, Clippy, tests and
`cargo deny check` passed for this slice; the F5 phase remains incomplete.
