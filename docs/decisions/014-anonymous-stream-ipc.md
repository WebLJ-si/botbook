# Permit connected anonymous stream pairs

Status: implemented; native supported-kernel CI remains the compatibility gate.

Pinned Codex 0.146.0 needs `socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0)` during local startup. Denying every socketpair prevented startup in an empty native ARM Linux fixture. The exact resource limits and other seccomp rules were retained while reproducing this failure.

Permit only protocol zero, AF_UNIX and four exact stream types: SOCK_STREAM with neither, either or both of CLOEXEC/NONBLOCK. Unknown flags, datagram pairs, sequenced-packet pairs, other domains and nonzero protocols remain denied. Creating an ordinary AF_UNIX socket remains denied.

Datagram pairs are deliberately excluded: a positive-control fixture reconnected one to an external pathname listener. Connected stream pairs behave differently. In five states (connected, local shutdown, peer shutdown, peer closed, local shutdown plus peer closed), the regression requires AF_UNSPEC disconnect to fail with EINVAL and external connect/sendto to fail with EISCONN. A pair can acquire a pathname with bind, but listen must fail with EINVAL. An independently opened parent listener must receive no connection.

The fixed enforcement probe and Linux tests exercise these boundaries. One test installs the actual generated seccomp filter and checks allowed flags and rejected socket families/types/protocols. The AF_UNSPEC libc call has a narrow safety comment and is exercised by the tests and probe. These checks do not authorize passing arbitrary pre-opened IPC descriptors to a model process.

Evidence: native ARM Linux tests, clippy and a pinned Codex version-only fixture pass with the candidate restriction and existing limits. Docker Desktop lacks Landlock, so its enforcement probe still correctly reports unavailable. Native x86 Linux CI must independently verify the final helper and vendor startup; no provider login or model request is established by version output.

Kernel behavior was checked against [Linux v6.18 UNIX socket implementation](https://github.com/torvalds/linux/blob/v6.18/net/unix/af_unix.c) (`unix_socketpair`, `unix_stream_connect`, `unix_shutdown`, `unix_listen`) and [connect(2)](https://github.com/mkerrisk/man-pages/blob/master/man2/connect.2).
