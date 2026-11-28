# F4 SMTP sending and approval contract

## Current behavior

The implementation guide requires a built-in IMAP/SMTP application, read-only by default, with sending requiring approval. The repository's current mail slice is inbound-oriented: administrator-managed IMAP rule metadata, encrypted credentials, parser/receipt boundaries, and a worker interface. No SMTP transport, outgoing message queue, mail-send task tool, recipient policy, or per-send approval endpoint was found. `docs/ui-build-guide.md` also marks the IMAP/SMTP application unimplemented.

## Safe boundary

Do not treat a generated draft, email body, webhook text, or other external content as approval. Existing task approval approves task execution; it does not establish a separate authorization to transmit an email. Do not add an SMTP library, network sender, or credential field by inferring a server, account, recipient rule, or retry policy.

## Q25 owner decisions

Before implementing SMTP, decide:

1. Which organization/profile owns the sender identity, who configures it, and which TLS/authentication methods and host restrictions are supported. Credentials must be write-only and encrypted under the existing secret boundary.
2. Whether approval is required for every individual message or can be granted to a tightly bounded sender/recipient policy. Specify recipient, CC/BCC, attachment, size and content constraints; do not permit header injection or silent external recipients.
3. Whether generated messages begin as durable drafts, what human-readable confirmation is shown, how approval is recorded and revoked, and whether approval binds exact recipients, subject, body digest and attachments.
4. What idempotency, retry, timeout, cancellation, delivery-result, audit and retention behavior applies after a timeout where SMTP delivery may have succeeded but the response was lost.

## Acceptance after policy

Tests should prove default-off sending, sender/recipient scoping, explicit approval bound to immutable message contents, no send after revoke or content change, bounded MIME/attachments, TLS validation, idempotent retry behavior, sanitized logs/audit, and no message transmission from untrusted content without approval. Production mail-provider compatibility remains a separate COULD NOT TEST item until an operator configures a test server.

No source behavior, transport dependency, network call, credential, or migration was added by this contract. SMTP sending remains NOT DONE pending Q25.
