-- Dedicated bridge credentials can never be upgraded to ordinary API authority.
ALTER TABLE tokens ADD COLUMN purpose TEXT NOT NULL DEFAULT 'general' CHECK(purpose IN ('general','bridge'));
CREATE TRIGGER token_purpose_immutable BEFORE UPDATE OF purpose ON tokens
WHEN OLD.purpose IS NOT NEW.purpose
BEGIN SELECT RAISE(ABORT,'immutable_token_purpose'); END;
CREATE TABLE bridge_receiver_grants (
    token_id TEXT PRIMARY KEY REFERENCES tokens(id),
    bridge_id TEXT NOT NULL REFERENCES cross_organization_bridges(id),
    issuer_token_id TEXT NOT NULL REFERENCES tokens(id),
    source_organization_id TEXT NOT NULL,
    source_node_id TEXT NOT NULL,
    destination_organization_id TEXT NOT NULL,
    destination_node_id TEXT NOT NULL,
    revoked INTEGER NOT NULL DEFAULT 0 CHECK(revoked IN (0,1))
);
CREATE TRIGGER bridge_receiver_grant_immutable BEFORE UPDATE ON bridge_receiver_grants
WHEN OLD.token_id IS NOT NEW.token_id OR OLD.bridge_id IS NOT NEW.bridge_id OR OLD.issuer_token_id IS NOT NEW.issuer_token_id
 OR OLD.source_organization_id IS NOT NEW.source_organization_id OR OLD.source_node_id IS NOT NEW.source_node_id
 OR OLD.destination_organization_id IS NOT NEW.destination_organization_id OR OLD.destination_node_id IS NOT NEW.destination_node_id
BEGIN SELECT RAISE(ABORT,'immutable_bridge_grant'); END;
CREATE TABLE bridge_targets (
    bridge_id TEXT PRIMARY KEY REFERENCES cross_organization_bridges(id),
    origin TEXT NOT NULL,
    additional_ca_pem TEXT CHECK(additional_ca_pem IS NULL OR length(CAST(additional_ca_pem AS BLOB))<=65536),
    receiver_token BLOB NOT NULL,
    configured_by TEXT NOT NULL REFERENCES users(id)
);
CREATE TABLE bridge_inbox (
    message_id TEXT PRIMARY KEY,
    bridge_id TEXT NOT NULL REFERENCES cross_organization_bridges(id),
    envelope TEXT NOT NULL CHECK(json_valid(envelope)),
    state TEXT NOT NULL DEFAULT 'pending_review' CHECK(state IN ('pending_review','accepted','rejected')),
    received_at INTEGER NOT NULL,
    reviewed_by TEXT REFERENCES users(id),
    reviewed_at INTEGER,
    room_id TEXT REFERENCES collaboration_rooms(id),
    room_message_id TEXT UNIQUE REFERENCES collaboration_messages(id),
    CHECK((state='pending_review' AND reviewed_by IS NULL AND reviewed_at IS NULL AND room_id IS NULL AND room_message_id IS NULL)
       OR (state='rejected' AND reviewed_by IS NOT NULL AND reviewed_at IS NOT NULL AND room_id IS NULL AND room_message_id IS NULL)
       OR (state='accepted' AND reviewed_by IS NOT NULL AND reviewed_at IS NOT NULL AND room_id IS NOT NULL AND room_message_id IS NOT NULL))
);
CREATE TABLE bridge_outbox (
    message_id TEXT PRIMARY KEY,
    bridge_id TEXT NOT NULL REFERENCES cross_organization_bridges(id),
    envelope TEXT NOT NULL CHECK(json_valid(envelope)),
    created_by TEXT NOT NULL REFERENCES users(id),
    authorization_token_id TEXT NOT NULL REFERENCES tokens(id),
    idempotency_key TEXT NOT NULL CHECK(length(CAST(idempotency_key AS BLOB)) BETWEEN 1 AND 128),
    state TEXT NOT NULL DEFAULT 'ready' CHECK(state IN ('ready','inflight','delivered','uncertain')),
    attempts INTEGER NOT NULL DEFAULT 0 CHECK(attempts>=0),
    claimed_user_id TEXT REFERENCES users(id),
    claimed_token_id TEXT REFERENCES tokens(id),
    updated_at INTEGER NOT NULL,
    UNIQUE(created_by,idempotency_key)
);
CREATE TRIGGER bridge_inbox_envelope_immutable BEFORE UPDATE OF envelope,bridge_id,message_id ON bridge_inbox
BEGIN SELECT RAISE(ABORT,'immutable_bridge_inbox'); END;
CREATE TRIGGER bridge_outbox_envelope_immutable BEFORE UPDATE OF envelope,bridge_id,message_id,created_by,authorization_token_id,idempotency_key ON bridge_outbox
BEGIN SELECT RAISE(ABORT,'immutable_bridge_outbox'); END;
PRAGMA user_version=12;
