# 016: Store remote-desktop approval metadata without a transport

- Status: Provisional; requires review during F4/F5 integration.
- Decision: Keep remote-desktop authorization fail-closed and metadata-only. Node records use opaque admin-created IDs. Requester identity comes from the authenticated principal. Each view session is bound to a task created by that requester in the same organization. An administrator approves each view session; input needs a distinct short-lived grant bound to that session and task. Grant revocation requires the current revision and advances it.
- Safety boundary: These records do not authenticate a node or create, observe, or close a screen transport. Mutual-TLS enrollment, supported protocol/OS, and active-session revocation remain unresolved and NOT DONE / COULD NOT TEST.
- Persistence: This isolated branch keeps provisional migration 040. Multiple feature branches claim 040, so the final integration order remains unresolved; do not renumber until the canonical stack and any installed-database lineage are checked.
- Consequence: Do not expose a “connected” state or claim that revocation terminates an active session until transport lifecycle enforcement exists.
