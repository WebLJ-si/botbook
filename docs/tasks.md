# Queue and history discovery

`GET /v1/orgs/{org}/tasks` returns metadata for tasks the authenticated caller can currently read. It supports optional `state`, `before` and `limit` query parameters.

```text
GET /v1/orgs/{org}/tasks?state=queued&limit=50
```

States are `awaiting_approval`, `waiting_bus`, `waiting_question`, `queued`, `running`, `completed` and `failed`. Omit state to include all states. A task waiting on a collaboration bus request or human question appears only under its matching wait state, not `queued`; after a terminal answer, failure or expiry, the same task emits `queued` and resumes. Limit defaults to 50 and must be 1–100. Unsupported query fields, states and nonpositive cursors are rejected.

The response contains `tasks` and `next_before`. Tasks appear newest first by their stable enqueue sequence, including across restart. Pass the returned next_before as the next request's before value to read older tasks. Null means no older visible rows existed in that page's snapshot. State and permissions are evaluated again on each request; pagination is not a frozen multi-request snapshot.

Each summary contains ID, state, shared flag, execution kind, error key, agent/profile/session IDs and creation time (Unix seconds). Prompts and answers are excluded. Fetch authorized `GET /tasks/{task}` details and task SSE when the user selects a task.

## Visibility

Visibility matches the existing individual task route. Ordinary non-guest organization members can read organization task metadata. Guests receive only ordinary shared tasks; generated room tasks require organization-member permissions. Private-group tasks require current ownership of a participating agent's profile, or an administrator/owner role. Removing membership revokes subsequent listing access, as it already revokes task/event reads.

Filtering happens in SQL before pagination. Hidden group IDs do not appear in pages or cause incomplete pages of otherwise visible tasks. Reads require a current general token and revalidate current role/scope/expiry in the read transaction. Listing does not grant task approval, profile execution or credential access.

## Verification

Store/API tests cover bounded pagination without duplicate IDs, state filters, guest/shared scope, current private-group membership and its removal, revoked/foreign tokens and query validation. Actual daemon and Docker collaboration smokes check that owner listings include group jobs while unauthorized reader listings omit them. No model request is needed for these checks.

Schema 015 adds state/enqueue and shared/enqueue indexes. Reference: offline SQLite `queryplanner.md` §1.6, [multi-column indexes](https://www.sqlite.org/queryplanner.html#multi_column_indices).
