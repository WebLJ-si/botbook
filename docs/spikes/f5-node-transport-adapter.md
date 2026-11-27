# F5 remote-node certificate transport adapter

## Evidence from this checkout

The feature branch has an organization-local approved-node fingerprint CRUD API and pure DER/pin comparison, but no remote-node connector, TLS server/listener, node-agent runtime, connection registry, or revocation-to-live-connection path.

Existing TLS clients are for different protocols:

- `crates/channels/src/organization_bridge.rs` uses `reqwest::Client` for an operator-selected HTTPS bridge origin and a destination-issued bearer credential. Its optional CA bundle extends trust; module comments explicitly distinguish it from mutual TLS.
- `crates/channels/src/diagnostics.rs` uses a configured HTTPS collector and collector credential, not a node-agent transport.
- `crates/drivers/src/openai_endpoint.rs` is an OpenAI-compatible HTTP client.

None receives an organization/node certificate pin, provides node client-certificate authentication, or has a revocation hook. Reusing them would conflate different trust and authorization domains.

## Locked TLS API evidence

`Cargo.lock` selects reqwest 0.13.5, rustls 0.23.46, rustls-platform-verifier 0.7.1 and hyper-rustls 0.27.10. The workspace enables reqwest's `rustls` feature but does not declare rustls as a direct workspace dependency.

The exact locked reqwest source under the local Cargo registry shows:

- `ClientBuilder::tls_certs_merge` adds configured certificates to trust roots; it is CA trust configuration, not an end-entity leaf fingerprint pin.
- `tls_certs_only` disables built-in/native roots and uses only supplied roots; also not a normal-root-plus-leaf-pin verifier.
- `tls_info` exposes a DER peer certificate on a response. This is after the request and response path has run, too late to prevent sending credentials or request contents to an incorrectly pinned peer.
- `tls_backend_preconfigured` accepts a rustls `ClientConfig`, but reqwest documents the backend internals as having no semver stability and requires exact version synchronization.

Rustls 0.23.46 has distinct client/server verification traits: incoming mTLS client certificates use `ClientCertVerifier` and `WebPkiClientVerifier::builder(Arc<RootCertStore>)`; outgoing clients use `ServerCertVerifier` and `WebPkiServerVerifier`. A safe custom pin wrapper must delegate ordinary chain verification and TLS 1.2/1.3 handshake-signature verification to the appropriate WebPKI verifier, then check the presented leaf DER fingerprint. The outgoing-server verifier must also retain endpoint-name verification. A verifier that merely compares the digest and returns success would bypass chain/signature validation and is not acceptable. No such wrapper or node transport was added.

## Blocker and narrow adapter seam

The guide describes a node agent initiating an outbound mutually authenticated connection. That direction requires a server-side TLS listener/client-certificate verifier plus a node-agent connector; this server currently has neither. The just-added pin API also does not settle how client keys are provisioned or how a pin revision reaches and closes active connections. If a different server-initiated connection is intended, the peer role and trust model need an explicit decision. The generic outbound reqwest clients therefore are not a safe established transport to extend.

Before implementation, define a dedicated `RemoteNodeTransport` boundary with a server-side mTLS acceptor and node-side connector. The server verifier must resolve the expected `(organization_id, node_id, pin_revision)` from trusted enrollment/handshake context and compare the client leaf DER digest only after the ordinary chain/client-auth validation succeeds. For any server-initiated connection mode, the client side must likewise preserve normal roots and endpoint-name validation before applying a server leaf pin. Both paths fail closed for absent, revoked, wrong-org/node, malformed, or changed-revision pins; no application payload may be processed before verification completes. Rotation/revocation must prevent new connections and signal an authenticated active-connection registry to close existing sessions. Keep credentials profile/node-local and do not copy them between profiles.

Once the deployment direction and server/client certificate roles are decided, add a protocol fixture using generated test certificates for: valid chain+hostname+pin, wrong hostname, untrusted chain, wrong pin, missing/revoked pin, wrong org/node, rotation during connect, and revoke while active. These are future deterministic tests only; no TLS handshake or live node was exercised in this documentation slice.

## Implementation and test sequence

1. Decide the mTLS direction, certificate roles, trust roots, endpoint identity, and node/client-key provisioning. Keep the server's organization/node mapping authoritative; never accept tenant identity solely from a certificate subject or caller field.
2. Implement the transport boundary and standard WebPKI chain/signature checks first. Inbound node-agent connections need required client authentication; any server-initiated mode also needs hostname verification. Add the leaf-DER pin as an additional condition, never as a replacement for PKI checks.
3. Bind a connection to `(organization_id, node_id, pin_revision)` only after handshake identity and current stored pin match. Re-read the pin revision before authorizing each operation; missing/revoked/stale/wrong-scope pins fail closed.
4. Track active connections with an authenticated connection ID and pinned revision. In the same transaction as rotation/revocation, increment the pin revision, audit, and persist close intent for active connections. A dispatcher closes sockets; every operation also checks current revision so a delayed close cannot authorize further actions. On restart, do not restore a connection as active; require a fresh mTLS handshake.
5. Test identity, scope, pin, rotation, revoke, restart and close races with synthetic certificates and a local deterministic transport fixture. Keep live-host, hardware, and deployment evidence separate from those fixture results.

This sequence is a future design proposal. There is no active-connection table/outbox in this slice, so the rotation/revoke endpoints currently revoke pin metadata only; they do not close sessions.

## Owner decision table

Q14 is the single owner-decision record for node mTLS. Q10 already captures remote-desktop user/session policy, and Q13 captures migration lineage; this table does not create duplicate questions. No answer below is selected. Implementation must remain disabled and fail closed until the necessary decisions are recorded.

| Area | Owner choice still needed | Implementation and evidence after the choice |
|---|---|---|
| Listener direction and deployment location | The guide describes a node agent initiating outbound mTLS. Confirm this topology or state an alternative, where the server listener runs, how it is bound/exposed, and what private network/DNS/firewall path is allowed. | Add the dedicated listener/connector in the chosen deployment component; prove disabled-by-default behavior, authorized bind/reachability and clean shutdown in a local deployment fixture. Do not expose host RDP/VNC. |
| Certificate roles and issuer | Decide who issues controller/server and node/client certificates, which trust roots each side accepts, how roots rotate/revoke, and where each private key is generated, stored, backed up and revoked. | Add node-local key provisioning and server trust configuration; verify mutual chain validation and handshake signatures with generated local CA fixtures. No keys may be copied between profiles/nodes. |
| Node identity registration | Decide how an authenticated enrollment binds a certificate to the existing opaque `(organization_id, node_id)` and who may approve/re-enroll it. Certificate subject text alone must not select a tenant. | Implement an authenticated registration/rotation flow and resolve tenant/node from trusted enrollment state before application data; test wrong org/node and unregistered identity denial. |
| Which leaf certificate is pinned | Decide whether this pin table represents the node/client leaf, the controller/server leaf, or whether both sides need distinct pins; decide whether a CA-signed leaf or a directly issued certificate is expected. | Keep separate typed pin roles if both directions need pins. Compare the selected leaf DER digest only after normal PKI validation. Test wrong leaf, wrong role, wrong pin and correct chain+pin. |
| Chain and endpoint-name policy | Decide trust-store source, certificate validity/revocation policy, allowed server DNS/SAN names for the node connector, and client-certificate identity rules for the listener. | Preserve ordinary certificate-chain and handshake-signature checks; enforce server hostname/SAN on the node client. Add a leaf pin as an additional check, never as a substitute. Test untrusted chain, expired/invalid cert, wrong hostname and bad handshake signature. |
| Pin rotation and active revocation | Confirm the required close semantics and timing for active connections, expiry, operator revocation and key compromise; the guide requires revocation/expiry to close an active session. | On revisioned pin mutation, atomically persist audit and close intent for matching active connection IDs. Recheck current revision on every operation, close the socket asynchronously, and require a new handshake after restart. Test rotate/revoke races, delayed close, expiry and restart. |
| Deployment and operation | Decide which service owns listener availability, port/address and firewall rules, health/readiness behavior, node identity bootstrap, and how operators inspect/revoke connected nodes. | Add explicit default-off config, private-network deployment and audited status controls; verify no listener when disabled, no public RDP/VNC exposure, and fail-closed startup when trust/pin configuration is absent. |

## Future protocol acceptance requirements (not implemented)

These are transport requirements, not a selected deployment design. The guide's node-initiated connection is the current reference; Q14 still leaves direction, listener location and certificate roles for the owner. Whichever side initiates, a connection must not be considered authenticated until all applicable checks below pass.

### Identity and handshake

- The authenticated application identity is exactly `(organization_id, node_id, pin_revision, peer_leaf_sha256)`. Resolve organization and node through trusted enrollment/registration state. Never derive tenant scope solely from a certificate subject, SNI value, route parameter or peer-supplied organization/node field.
- Complete ordinary PKIX chain validation to the owner-approved trust root and validate certificate validity and TLS handshake signatures. Require a client certificate for mTLS. A correct fingerprint alone cannot make an untrusted or invalid certificate acceptable.
- Whenever a client connects to a server, validate the configured endpoint DNS identity against the server certificate SAN using the standard hostname verifier. Do not substitute the pin for hostname validation.
- After peer chain validation, resolve the owner-selected leaf-certificate role and load the current approved pin for the exact registered org/node. Compare the bounded leaf DER SHA-256 with that pin and bind the resulting connection to its current revision. The pin role remains an owner decision; do not reinterpret the existing generic node pin field without recording that choice.
- Re-read the active pin/revision after the handshake and before accepting application-protocol bytes. If revocation or rotation changed it during setup, abort the connection. Do not read, dispatch or persist application payload before identity and pin checks finish.
- Missing registration, absent/revoked pin, wrong org/node, invalid chain, bad SAN/hostname, wrong leaf role, fingerprint mismatch, expired certificate or stale revision all fail closed. Error/audit output contains identifiers and reason codes only, never private key material or raw protocol payload.

### Lifecycle and reconnect

- Enrollment must bind an owner-approved node identity to one organization and certificate role. A certificate cannot self-assign an organization or node.
- A committed rotation/revocation increments the pin revision and audits the change. It denies new handshakes using the old pin immediately and persists close intent for active connections authenticated under the prior revision.
- Every privileged connection operation revalidates active connection ID, org/node and current pin revision in the same transaction as its protected side effect. It must deny immediately after revision change even if socket closure is delayed; close delivery is idempotent and retryable.
- Expiry/revocation closes active sessions as required by the guide. After process restart, no old connection is restored as authenticated; the node must complete a fresh handshake against the current pin revision.
- Reconnect accepts only the then-current approved certificate role and pin. A stale cached pin/revision is not an offline fallback. Rotation races either complete under the old revision before the update transaction commits, or fail closed after it commits; no operation may cross that boundary without revalidation.

### Future transport test matrix

Every row is a proposed test, not current coverage. Use generated local certs and a deterministic loopback fixture; make no external network calls. The existing `certificate_der_fingerprint_matches_only_the_approved_fixed_length_pin` test is a metadata/helper test only: it does not exercise a rustls verifier, handshake, listener or live registry.

| Case | Fixture and rustls boundary | Required assertion | Requires | Current evidence |
|---|---|---|---|---|
| Valid mTLS identity | Test CA issues server and client leaves; `WebPkiClientVerifier` validates the presented node/client chain; the node client validates the server through `WebPkiServerVerifier` and configured `ServerName`. | Both chains and handshake signatures validate, server SAN matches, selected leaf pin matches, trusted registration resolves exactly `(org,node,revision)`, and only then may application bytes be accepted. | Future listener, node connector, trust setup and identity resolver. | None; no handshake exists. |
| Invalid CA/chain | Present untrusted issuer, expired/not-yet-valid certificate, malformed chain, missing required client cert, or invalid handshake signature to each applicable side. | Standard PKIX and TLS signature verification rejects before pin success can authorize application data. | Future listener/connector and real rustls test handshake; keep WebPKI checks in `ClientCertVerifier`/`ServerCertVerifier` wrappers. | None; pin hashing is not chain validation. |
| SAN/hostname mismatch | Node client connects to a test `ServerName` that is absent from the server leaf SAN; include a valid chain and matching fingerprint to isolate hostname behavior. | Hostname validation rejects even though chain and pin pass; do not fall back to certificate CN or pin-only acceptance. | Future node client and configured endpoint identity. | None; no client exists. |
| Pin mismatch / wrong leaf role | Valid chain and hostname, but presented leaf DER differs from the currently approved pin or is the opposite certificate role from the owner-selected role. | Reject during handshake before payload; retain normal chain/signature/hostname validation, then apply the pin as an additional check. | Future verifier adapter and selected pin role. | Pure DER/pin helper covers supplied bytes only; no transport test. |
| Wrong org/node or unregistered peer | Use a valid trusted leaf and matching digest, but map registration to another org/node or provide no registration. | Do not derive tenant from SAN, subject, SNI, route or peer field; reject before application protocol and audit only bounded identifiers/reason. | Future listener plus authenticated registration/identity resolver. | Helper compares expected IDs supplied by its caller; no authenticated transport mapping exists. |
| Stale/revoked pin before or during handshake | Load active revision, pause test handshake, rotate/revoke the pin, then resume before protocol admission. | Re-read the pin after handshake; if state/revision changed, abort and accept no payload. New handshakes with old pin fail. | Future listener, live store lookup and revision check. | Store lifecycle tests cover metadata CAS/revoke only; no handshake race coverage. |
| Concurrent rotation during a live session | Barrier an authorized operation at its admission boundary; commit rotation/revocation between checks; release the operation and close worker. | Total order is explicit: operation may commit before pin change, or must deny after it; no protected side effect can cross a committed revision change. Close intent is durable and duplicate close delivery is idempotent. | Future connection registry, close-intent/outbox and operation authorization transaction. | None; no active-session state exists. |
| Close timeout or orphaned session | Make socket close fail/time out after close intent is durable; retry delivery and attempt another privileged operation on the old connection. | Operation is denied immediately by revision/state even while the socket remains; retry closes once possible; orphan/restart recovery never restores authorization. | Future connection registry, durable close-intent dispatcher and recovery. | None; revocation currently changes pin metadata only. |
| Reconnect after restart | Establish a session, restart the server/agent fixture, then try the old session and reconnect with both old and current leaf pins. | Old connection cannot resume; old/revoked pin is rejected; only a fresh handshake using the current approved identity/revision succeeds. | Future daemon listener, registry restart path and connector. | None; no connection lifecycle exists. |
| Default-off / deployment bind | Start the future service with no transport configuration and then with an approved local fixture bind. | Disabled mode opens no listener; enabled mode binds only the operator-approved endpoint and exposes no public RDP/VNC port; logs omit keys and raw payload. | Future config, listener supervision and deployment fixture. | None; no listener exists. |

Rustls verifier tests must delegate ordinary chain and TLS 1.2/1.3 handshake-signature verification to `WebPkiClientVerifier`/`WebPkiServerVerifier`; outgoing server connections must also preserve `ServerName` hostname validation. A fingerprint-only verifier that returns success is not acceptable. The implementation guide's broader F5 gate additionally requires two local nodes to exchange data over mTLS with a verified file checksum and remote-desktop default/view-only/grant/revocation behavior. The current certificate metadata sub-gate proves none of these protocol requirements. All rows remain **NOT DONE / COULD NOT TEST** until transport code and fixtures are implemented and run.

## Implementation tasks after owner decisions

1. Record Q14 answers and convert them to typed configuration and an explicit trust/identity boundary. Keep `ApprovedNodeCertificate` metadata from being treated as proof of a live peer.
2. Implement the selected certificate issuer/bootstrap and node identity registration; bind the verified connection to one org, node and pin revision.
3. Add a dedicated mTLS listener and node agent for the selected direction. Use normal chain and handshake-signature verification plus the selected leaf pin; add endpoint-name verification wherever a client connects to a server.
4. Add connection registry and durable close-intent behavior for rotation/revocation/expiry. Every operation checks the current pin revision; restart restores no authenticated connection.
5. Add deterministic generated-certificate tests for valid mTLS and checksum-verified transfer between two local nodes, wrong trust/name/identity/pin, missing or revoked pin, rotation/revoke races, close delivery and restart. The full F5 gate must also prove remote-desktop default denial, view-only input denial, separately granted control, audit and active-session revocation/expiry.

Until the owner choices and implementation evidence exist, transport stays **NOT DONE / COULD NOT TEST**. The current metadata sub-gate has no network operation and proves none of the listener, handshake, identity, transfer or live-close behavior in this table.

## State

Remote-node mTLS remains **NOT DONE / COULD NOT TEST**. This checkout makes no remote desktop, file-transfer, listener, handshake, peer identity, or active-session revocation claim. Static source and lockfile inspection only; no Cargo or Docker was run.
