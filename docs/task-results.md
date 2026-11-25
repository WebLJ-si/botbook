# Structured task results and collections

This is the implemented F3 result-storage slice. It uses a deliberately small fixed-field schema rather than accepting JSON Schema references or SQL table names from a task.

## Configure a schema

An owner/admin token with admin scope can list schemas:

```http
GET /v1/orgs/{org}/result-schemas
```

Create or revise one collection schema with optimistic concurrency:

```http
PUT /v1/orgs/{org}/result-schemas
Content-Type: application/json

{
  "expected_revision": 0,
  "definition": {
    "collection": "inventory",
    "natural_key_field": "sku",
    "fields": [
      {"name": "sku", "field_type": "string", "required": true},
      {"name": "quantity", "field_type": "integer", "required": true},
      {"name": "active", "field_type": "boolean", "required": false}
    ]
  }
}
```

Collection and field names are lowercase ASCII labels (letters, digits, underscores), at most 64 bytes. Schemas allow 1–32 unique fields, at most 16 KiB encoded. Supported field types are `string`, `integer`, `number`, and `boolean`; additional properties and wrong types are rejected. The natural-key field must be a required string. Revision `0` creates a schema; updates must supply its current revision. Once any task submits a result for a collection, its schema is frozen so historical natural-key meaning cannot change. There is no schema delete or migration operation yet.

Schema writes are authenticated, admin-role/scope checked, revision checked, and audited. The SQL schema and collection names are bound values in one fixed set of tables; they are never interpolated as SQL identifiers.

## Submit from a running collaboration task

An authorized collaboration task can call the fixed `submit_result` host tool with a collection label and JSON object:

```json
{
  "tool": "submit_result",
  "arguments": {
    "collection": "inventory",
    "value": {"sku": "SKU-1", "quantity": 5}
  }
}
```

The tool accepts at most 64 KiB encoded JSON. It permits one immutable submission per task. Repeating the same schema/value for that task is idempotent; a conflicting second value returns a conflict. The host derives the responsible actor and task from persisted provenance. For a bus recipient, it rechecks current source authority, recipient room membership, active deadline/delivery, current execution grant, current user/profile, and the task's frozen profile binding in the same SQLite write transaction. A revoked or rebound recipient cannot write a result.

Each task submission is retained separately. In the same transaction, the current collection document is inserted or replaced by `(schema_id, natural_key)`, with an incrementing document revision and audit event. An audit failure rolls back both writes. An upsert to the same natural key from a later task changes the current document but retains the earlier task submission.

## Read collection documents

Only an owner/admin with an admin-scoped token can read collection values:

```http
GET /v1/orgs/{org}/collections/inventory/records?limit=100
GET /v1/orgs/{org}/collections/inventory/records?after=SKU-100&limit=100
```

The page size is 1–100. Results are ordered by natural key. To fetch the next page, pass the last returned `natural_key` as `after`; the next query uses a strict greater-than cursor so rows do not repeat. Natural keys are limited to 256 bytes.

Limits are 100 schemas per organization, 10,000 current documents per collection, and 100,000 task submissions per schema. Collection rows expose their latest task ID and structured value, not the task input or ordinary output. The read endpoint is admin-only because result values may be sensitive.

## Remaining F3 work

This is an explicit result tool, not a schema automatically attached to every agent or task. There is no per-agent schema assignment, schema deletion/migration, nested object/array schema support, retention policy, UI, or general API for submitting a result as a human. Delegation/departments, chat questions/buttons, complete sender continuation, and broader task-result lifecycle remain incomplete. `docs/PROGRESS.md` and `scripts/gate-f3.sh` keep these limits visible.

Implementation guidance consulted: `Library/Programming/SQL/SQLite Docs/lang_transaction.md`, `Library/Programming/SQL/SQLite Docs/foreignkeys.md`, and `Reference/json-validation-boundaries.md`.
