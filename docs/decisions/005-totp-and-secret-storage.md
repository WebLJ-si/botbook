# 005 — TOTP first, encrypted retrievable secrets
Context: initial authentication lacked a second factor; some future provider/email secrets will also need retrieval.
Decision: implement TOTP (SHA-1, 6 digits, 30 seconds, skew 1) before passkeys. Use totp-rs 6.0.0's checked builder/step API and RFC 6238 single-use semantics.
Decision: confirm with password/code; invalidate existing tokens; issue eight high-entropy hash-only recovery codes. Disable requires password plus a factor and revokes tokens.
Decision: encrypt TOTP secrets with XChaCha20-Poly1305, versioned envelopes and user/purpose AAD; atomically publish a private DATA_DIR key. Missing required key fails closed.
Consequences: a DB-only backup needs the separately protected application key to restore encrypted state; whole-DATA_DIR compromise defeats this encryption. Passkeys/key rotation/full-server backups remain pending.
References: https://datatracker.ietf.org/doc/html/rfc6238 ; https://docs.rs/totp-rs/6.0.0 ; https://docs.rs/chacha20poly1305/0.10.1
Verification: RFC vector, replay/concurrency tests, ciphertext tamper/binding, key loss, and actual-process MFA smoke passed.
