# 007 — Private profiles and immutable task bindings
Context: daemon initially had only the bootstrap mock profile/lead and no profile management API.
Decision: profile metadata is admin-managed; directories derive from UUIDs only, with distinct home/config/workspace, no credential import and symlink rejection.
Decision: Claude subscription opt-in is explicit/off by default; real CLI profiles remain unavailable until login, protocol and sandbox proofs exist.
Decision: capture agent/profile IDs at enqueue; a later rebind cannot reroute existing work. Never substitute mock output for an unavailable CLI profile.
Consequences: metadata and profile storage are usable, but this does not complete real CLI integration or automatic login. No API returns local credential files.
Verification: path/binding/permission tests and actual-process profile/agent/failed-CLI/bound-mock flow; core checks pass.
