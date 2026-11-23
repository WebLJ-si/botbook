# Durable Telegram gateway and cooperative shutdown

Status: implemented; fake/local transport verification only, real Telegram account unverified.

## Acceptance

An enabled channel uses one immutable member/write identity. Each accepted provider update maps to a stable idempotency key and one durable task/history message. The inbox and task enqueue can be separated by a crash; enqueue idempotency closes that gap on replay. Cursor acknowledgement follows complete-batch acceptance/intentional ignoring. The service authority and enabled state are rechecked inside write transactions, including after waiting for SQLite locks.

## Delivery

One journal row represents one bounded plain-text chunk. Commit inflight before issuing HTTP; persist sent only with a valid remote message ID. Any ambiguous request outcome, or interrupted inflight state at restart, becomes uncertain. A channel cannot send later chunks until an admin explicitly marks the uncertain chunk delivered or authorizes retry. Retrying can duplicate a remote message; do not infer remote failure from a timeout.

## Lifecycle

Poll/delivery tasks observe stop signals between completed cycles. Do not race cancellation against spawn_blocking or an issued send: dropping their awaiters does not undo work. Signal every group first, await both task handles, then perform recovery only for that joined channel. Re-enable cannot overlap a prior group. Fatal storage/supervisor failure triggers complete daemon cleanup while retaining the exclusive lock.

API blocking closures reserve shared lifecycle slots before submission, including password login. Reservations live in closures even if a handler is cancelled. Shutdown closes the API submission gate, signals/joins background workers, bounds only HTTP connection drainage, and waits for pending API work before releasing the lock. Existing internal finalization is allowed after API closure. No hard deadline abandons a mutator.

## Limits

Exactly-once remote delivery is not claimed. A kill/power loss can interrupt work; recovery is conservative. Production errors use English catalog labels; per-channel language preference is pending. No real provider calls were made. The feature does not enable real CLI execution, supply missing sandbox guarantees or complete all F1 acceptance.
