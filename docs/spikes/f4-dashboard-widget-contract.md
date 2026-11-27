# F4 dashboard widget contract gap

## Finding

The implementation guide requires a “dashboard specification, widget library and templates with SSE-driven refresh (zero tokens)” but does not define a widget schema, built-in widget set, template/layout format, configuration authority, or per-widget visibility policy. The UI build guide lists an Overview for observed backend/runtime state, visible tasks, and available agent/profile metadata, but does not describe a dashboard, widget catalog, or template API. Therefore a persisted widget/template API would invent product and authorization behavior.

The preceding `codex/f4-dashboard-refresh-events` slice supplies only authenticated organization invalidation: `GET /dashboard/events` emits a constant `dashboard.refresh` `{}` event and never returns dashboard data. It polls visible task events, rechecks access, and uses no model/provider calls. That route does not define which resources a dashboard can load.

## Acceptance matrix

| Area | Source-grounded current behavior | Missing contract / safe boundary |
|---|---|---|
| Overview intent | `docs/ui-build-guide.md` names “observed backend/runtime state, visible tasks, available agent/profile metadata.” | No dashboard-specific card/widget inventory, fields, ordering, empty state, or time range. Candidate metadata should reuse existing role-filtered reads. |
| Task summaries | `GET /tasks` returns bounded `TaskSummary` metadata. `OrgStore::list_tasks` checks current actor and applies guest/shared plus collaboration-room/current-agent-owner visibility before pagination. | Decide whether an overview widget is a recent visible-task list, state counts, or both. Counts require an explicit completeness/window contract; a 100-row page must not be described as organization totals. |
| Collaboration visibility | Group task rows are visible to admins, organization-room readers, or users who currently own an agent profile in that group; current room membership governs access. | Any room-specific widget must reuse current membership and must not keep cached data after removal. The guide does not say if the dashboard includes room content. |
| Usage and inefficiency | `/usage/planner` and `/inefficiency` are admin-only and explicitly bounded/observe-only. Provider quota remains unknown. | Never widen these reads to members/readers. Decide whether admins get separate widgets and what unknown/projected values mean. |
| Structured results | Collection/schema reads are admin-only; documents are content and can contain organization data. | Do not expose collection contents through a general member dashboard. An admin-only result widget requires a named schema/collection selection and content/size bounds. |
| Diagnostics | Central diagnostics are primary-server-owner-only, not general organization data. | No dashboard widget may proxy diagnostics to ordinary organization roles. |
| Widget schema/templates | No dashboard widget/template route, table, or core type exists. | Decide fixed built-in catalog versus persisted/custom templates; schema fields, versioning, author roles, audit, revision, size/count limits, deletion and default templates. No migration is justified before this contract exists. |
| Refresh and token use | The refresh SSE route emits only a constant invalidation and uses no agent/provider call. | “Zero tokens” can be retained as a hard acceptance criterion: widgets are deterministic REST/store reads, never an agent-generated dashboard. Event payload does not determine which widget changed. |

## Recommended bounded first contract

After Q22 is answered, start with a fixed, read-only catalog. Make each widget reference a server-defined data source rather than caller-supplied SQL, URLs, or arbitrary query expressions. Reuse existing authorization checks for each source at fetch time. Keep task metadata and agent/profile metadata candidates separate from admin-only planner, inefficiency, result, and owner-only diagnostics data. Do not persist per-user layouts or add arbitrary templates until configuration roles and limits are selected. Keep refresh as an invalidation; clients refetch current authorized data. No model/provider calls or automatic actions.

## Q22 decision needed

The owner needs to choose the first-release widget/data-source set and whether templates are fixed or user-configurable; specify which roles may configure layouts and which data sources remain admin/owner-only; and say whether the first backend slice should return visible task/agent metadata only or include explicitly selected admin reports. Until then, widget schemas/templates remain NOT DONE. The project UI remains owner-built; this is only a backend contract decision.

## Verification scope

`scripts/gate-f4-dashboard-widget-design.sh` checks that the source-grounded gap, role boundaries, zero-token rule, and unresolved Q22 remain documented. It is a no-Cargo design preflight, not a widget implementation or F4 phase gate.
