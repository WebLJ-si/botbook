# S3 — Linux sandbox (COULD NOT TEST)
Question: bubblewrap/Landlock under default Docker seccomp, without added capabilities.
Command: `docker info --format '{{.ServerVersion}}'`.
Observed: Docker API socket absent; host is macOS, not Linux.
Verdict: COULD NOT TEST. Docker client 29.0.1 is present; no daemon is reachable.
Plan effect: sandbox fails closed; no claim that Linux isolation works. No seccomp/capability relaxation chosen without evidence.
Pending: compare baseline, bubblewrap and Landlock on actual Linux under default seccomp. GPU likewise requires suitable Linux hardware; no GPU proof available here.
