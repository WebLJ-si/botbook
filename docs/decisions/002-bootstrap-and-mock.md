# 002 — Local setup and fail-closed execution
Context: source design missing; Docker daemon unavailable; isolated CLI profiles have no login.
Decision: begin with a local setup command and an explicit mock-only worker. Do not offer a remote unauthenticated setup route.
Decision: no real CLI execution until sandbox/profile/approval experiments pass. Never substitute an unsandboxed process for the sandbox.
Decision: preserve current branch per the owner's standing instruction, with small verified commits pushed to main.
Consequences: the initial server is an incomplete development foundation, not a production release; external CLI tests remain pending.
