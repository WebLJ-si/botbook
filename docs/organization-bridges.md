# Manual organization bridges

Each organization keeps its own users, provider profiles, application key and data directory. An administrator can send a specific message to an explicitly approved organization/node pair. Incoming content first enters a review inbox. Publishing it to a local room requires a separate local administrator action.

Organization and node identifiers identify the intended audience. Authentication uses a receiver-issued credential over HTTPS; this protocol does not attest a remote machine or provide signed messages. Treat foreign message content as untrusted data.

## Establish a connection

All management requests require an administrator bearer token with admin scope. Paths below are relative to `/v1/orgs/{org}`. Use the existing `/node` endpoint to bind each organization to an immutable UUID before configuring bridges.

1. On each instance, create `/collaboration/bridges` metadata targeting the other organization's organization/node UUIDs, with the `manual_messages` capability. Both administrators explicitly enable their respective bridge through `/collaboration/bridges/{bridge}/enabled`. See [collaboration](collaboration.md) for these endpoints.
2. On the receiving instance, `POST /bridges/{bridge}/grants` with `{"expires_at":<Unix seconds>}`. Expiry cannot exceed the issuing administrator token's expiry. The response contains a one-time receiver credential and its token ID; the response disables caching. Deliver this credential through the administrators' secure configuration process.
3. On the sending instance, `PUT /bridges/{bridge}/target` with `origin`, `receiver_token` and optionally `additional_ca_pem`. The origin must be an HTTPS origin with no credentials, path, query or fragment. An optional public PEM CA bundle extends trust while retaining certificate and hostname verification. Only public CA certificates belong here.

Receiver credentials are stored as hashes at the receiver and encrypted under the sending instance's application key in its target configuration. They cannot authenticate ordinary API requests. Each grant is bound to the exact source/destination organization and node IDs and the live authority of its issuer. Revocation, expiry, loss of the issuing administrator's role, or disabling the receiving bridge prevents new receipts.

An administrator chooses the target network destination. Room content cannot select URLs. Deploy the receiving API behind an explicitly administered HTTPS reverse proxy; the default Docker gateway publishes only a local HTTP port. Neither Compose manifest creates public HTTPS hosting.

## Send and review

| Request | Result |
| --- | --- |
| `POST /bridges/{bridge}/outbox` with `Idempotency-Key` and `{"content":"…","ttl_seconds":300}` | Prepare a durable message; no network request yet. Content is at most 32 KiB; TTL is 1–3600 seconds. |
| `GET /bridges/outbox` | Inspect the latest 100 outgoing entries. |
| `POST /bridges/outbox/{message}/send` | Explicitly claim and attempt one HTTPS delivery. At most four send jobs run concurrently per process. |
| `GET /bridges/inbox` | Inspect the latest 100 incoming entries. |
| `POST /bridges/inbox/{message}/review` with `{"room_id":"<local room UUID>"}` | Atomically accept and publish one room message with author kind `bridge` (`bridge_id`, `reviewed_by`) and a foreign provenance link. Agent work it starts receives the text marked as untrusted. |
| The same review request with `{"room_id":null}` | Reject the message without publishing it. |
| `POST /bridges/grants/{token}/revoke` | Revoke the dedicated receiver credential. |

Prepared messages freeze their content and audience. Reusing an idempotency key with different content conflicts. The receiver deduplicates message IDs and rejects conflicting envelopes. It validates timestamps, audience and grant authority before accepting a receipt. A `delivered` sender state means the remote inbox returned a valid durable receipt; inspect the receipt's `pending_review`, `accepted` or `rejected` state separately. Delivery does not mean the message was published or executed.

No bridge worker automatically sends, retries, forwards history or starts remote agent jobs. After a local administrator accepts a message into a room, that room's independently enabled collaboration policy can process it under the ordinary local permissions and limits.

## Interrupted delivery

The outbox moves through `ready`, `inflight`, `delivered` and `uncertain`. Network errors and invalid receipts are conservative uncertainty: the receiver may already have committed the message. A daemon restart changes unfinished `inflight` entries to `uncertain`. Cancelling the HTTP caller does not cancel an already issued send job; shutdown waits for tracked work.

An administrator must inspect the destination inbox before resolving an uncertain send:

- `POST /bridges/outbox/{message}/retry` explicitly returns it to `ready`; a separate `/send` request makes another attempt with the same message ID. The original envelope must still be valid.
- `POST /bridges/outbox/{message}/reconcile` records it as delivered after external confirmation, without making a network request.

The transport disables redirects, inherited system proxies and automatic retries. It limits connection establishment to five seconds, the whole request to twenty seconds and response bodies to 1 MiB. Errors do not expose remote response bodies or receiver credentials.

## Verification

Store and API tests exercise authorization, dedicated token audiences, encryption, idempotency, atomic review, uncertainty recovery, cancellation and revoked-claimant finalization. Transport tests use synthetic local HTTP fixtures. The separate two-instance HTTPS process smoke tests the production TLS client against a temporary local CA; consult [progress](PROGRESS.md) for its latest executed result. Real separate-machine networking and real administrator credential exchange require testing on the destination deployments.
