# 009 — Default-off Telegram reference transport
Context: first optional channel is Telegram, while credentials and real accounts are unavailable and unsolicited external messages are not authorized.
Decision: implement a separately tested codec/HTTPS transport, disabled by default, with a fixed origin, no redirects/proxies/retries, bounded responses and redacted errors.
Decision: explicit chat/user allowlist, no bot-origin feedback, plain-text output, Unicode-safe chunks, caller-owned durable offset acknowledgement.
Consequences: daemon permissions/credentials/ingest/outbox are still required; do not call the channel feature complete. No real message sent. Partial send uncertainty must be journaled before gateway integration.
Dependency decision: allow CDLA-Permissive-2.0 only for webpki-root-certs 1.0.12, preserve its supplied text; no project license chosen.
Verification: local HTTP fixtures and five channel tests, alongside workspace checks; no Telegram account/model call.
