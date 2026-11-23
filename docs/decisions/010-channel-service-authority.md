# 010 — Default-off channels use attenuated server authority
Context: Telegram transport alone must not turn external message text into server administrator authority.
Decision: admin configuration references one session/chat and explicit Telegram users; stores a real member/write API token ID after authentication, never the raw server token or owner/admin authority.
Decision: immutable service-user identity across token rotation; runtime checks current expiry/revocation/role/scope. Encrypt bot credential with channel-bound AEAD, default disabled, approval required.
Decision: cap distinct configurations at eight and reject duplicate bot fingerprints within an organization, preventing multiple competing pollers for one bot.
Consequences: current scope is one chat/session per bot; activation/ingest/outbox still pending. No real provider requests in tests. Token-ID reference is not an HTTP authentication method.
Verification: 33 workspace tests + process smokes; no-reflection, role, encryption, revocation and same-identity rotation tests pass.
