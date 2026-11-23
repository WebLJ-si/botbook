# 004 — Password sessions and attenuated API tokens
Context: initial setup tokens existed, but password login and token lifecycle were missing.
Decision: one-hour login sessions, persistent per-account and org attempt budgets, two simultaneous Argon2 jobs per process.
Decision: authenticate unknown usernames against an existing Argon2 hash; return the same unauthorized response as wrong passwords.
Decision: child tokens cannot exceed either parent token scope/expiry or current role permissions. Rotation preserves expiry and invalidates the old token atomically.
Decision: readers/guests may manage their own credentials without gaining data-write permissions; administrators may revoke another user's token.
Consequences: fixed windows have boundary bursts and account denial-of-service tradeoffs; remote exposure remains disabled. MFA is the next hardening step.
