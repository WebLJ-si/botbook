use crate::{Launch, ProfilePaths, Result, SandboxError};
use landlock::{
    ABI, Access, AccessFs, AccessNet, CompatLevel, Compatible, NetPort, PathBeneath, PathFd,
    Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus, Scope,
};
use nix::{
    errno::Errno,
    libc,
    sys::resource::{Resource, getrlimit, setrlimit},
    unistd::{Pid, close, geteuid, setpgid, setsid},
};
use seccompiler::{
    BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter,
    SeccompRule,
};
use std::{
    collections::BTreeMap,
    fs,
    io::ErrorKind,
    net::{SocketAddr, TcpListener, TcpStream},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

fn limits() -> Result<()> {
    for (resource, ceiling) in [
        (Resource::RLIMIT_CORE, 0),
        (Resource::RLIMIT_CPU, 120),
        (Resource::RLIMIT_AS, 16 * 1024 * 1024 * 1024),
        (Resource::RLIMIT_FSIZE, 64 * 1024 * 1024),
        (Resource::RLIMIT_NOFILE, 256),
        (Resource::RLIMIT_NPROC, 128),
        (Resource::RLIMIT_STACK, 16 * 1024 * 1024),
    ] {
        let (inherited_soft, inherited_hard) =
            getrlimit(resource).map_err(|_| SandboxError::Unavailable)?;
        let hard = inherited_soft.min(inherited_hard).min(ceiling);
        setrlimit(resource, hard, hard).map_err(|_| SandboxError::Unavailable)?;
    }
    Ok(())
}

fn condition(index: u8, operation: SeccompCmpOp, value: u64) -> Result<SeccompCondition> {
    SeccompCondition::new(index, SeccompCmpArgLen::Dword, operation, value)
        .map_err(|_| SandboxError::Setup)
}

fn install_filter(rules: BTreeMap<i64, Vec<SeccompRule>>, errno: u32) -> Result<()> {
    let filter: BpfProgram = SeccompFilter::new(
        rules,
        SeccompAction::Allow,
        SeccompAction::Errno(errno),
        std::env::consts::ARCH
            .try_into()
            .map_err(|_| SandboxError::Unavailable)?,
    )
    .map_err(|_| SandboxError::Setup)?
    .try_into()
    .map_err(|_| SandboxError::Setup)?;
    seccompiler::apply_filter(&filter).map_err(|_| SandboxError::Unavailable)
}

fn seccomp() -> Result<()> {
    #[cfg(target_arch = "x86_64")]
    {
        // x32 shares AUDIT_ARCH_X86_64, so an architecture check alone does not
        // protect a syscall-number denylist. Reject the entire x32 syscall ABI.
        // Classic BPF: load seccomp_data.nr (offset 0), test __X32_SYSCALL_BIT,
        // return EPERM on a set bit, otherwise allow. The kernel validates BPF.
        let guard = [
            seccompiler::sock_filter {
                code: (libc::BPF_LD | libc::BPF_W | libc::BPF_ABS) as u16,
                jt: 0,
                jf: 0,
                k: 0,
            },
            seccompiler::sock_filter {
                code: (libc::BPF_JMP | libc::BPF_JSET | libc::BPF_K) as u16,
                jt: 0,
                jf: 1,
                k: 0x4000_0000,
            },
            seccompiler::sock_filter {
                code: (libc::BPF_RET | libc::BPF_K) as u16,
                jt: 0,
                jf: 0,
                k: libc::SECCOMP_RET_ERRNO | libc::EPERM as u32,
            },
            seccompiler::sock_filter {
                code: (libc::BPF_RET | libc::BPF_K) as u16,
                jt: 0,
                jf: 0,
                k: libc::SECCOMP_RET_ALLOW,
            },
        ];
        seccompiler::apply_filter(&guard).map_err(|_| SandboxError::Unavailable)?;
    }
    let mut rules: BTreeMap<_, _> = [
        libc::SYS_setsid,
        libc::SYS_setpgid,
        libc::SYS_ptrace,
        libc::SYS_process_vm_readv,
        libc::SYS_process_vm_writev,
        libc::SYS_pidfd_getfd,
        libc::SYS_unshare,
        libc::SYS_setns,
        libc::SYS_mount,
        libc::SYS_umount2,
        libc::SYS_pivot_root,
        libc::SYS_chroot,
        libc::SYS_bpf,
        libc::SYS_perf_event_open,
        libc::SYS_keyctl,
        libc::SYS_add_key,
        libc::SYS_request_key,
        libc::SYS_open_by_handle_at,
        libc::SYS_name_to_handle_at,
        libc::SYS_io_uring_setup,
    ]
    .into_iter()
    .map(|number| (number, Vec::new()))
    .collect();
    // ABI6 does not mediate pathname UNIX connections. New UNIX sockets stay denied below.
    // Permit only already-connected anonymous stream pairs, with the two standard flags.
    // Unlike datagram pairs, these cannot disconnect/reconnect or become listening sockets;
    // probe_stream_pair_boundaries exercises those invariants, including peer closure.
    let stream_types = [
        libc::SOCK_STREAM,
        libc::SOCK_STREAM | libc::SOCK_CLOEXEC,
        libc::SOCK_STREAM | libc::SOCK_NONBLOCK,
        libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
    ];
    rules.insert(
        libc::SYS_socketpair,
        vec![
            SeccompRule::new(vec![condition(0, SeccompCmpOp::Ne, libc::AF_UNIX as u64)?])
                .map_err(|_| SandboxError::Setup)?,
            SeccompRule::new(
                stream_types
                    .into_iter()
                    .map(|kind| condition(1, SeccompCmpOp::Ne, kind as u64))
                    .collect::<Result<Vec<_>>>()?,
            )
            .map_err(|_| SandboxError::Setup)?,
            SeccompRule::new(vec![condition(2, SeccompCmpOp::Ne, 0)?])
                .map_err(|_| SandboxError::Setup)?,
        ],
    );
    rules.insert(
        libc::SYS_socket,
        vec![
            SeccompRule::new(vec![
                condition(0, SeccompCmpOp::Ne, libc::AF_INET as u64)?,
                condition(0, SeccompCmpOp::Ne, libc::AF_INET6 as u64)?,
            ])
            .map_err(|_| SandboxError::Setup)?,
            SeccompRule::new(vec![condition(
                1,
                SeccompCmpOp::MaskedEq(0xf),
                libc::SOCK_RAW as u64,
            )?])
            .map_err(|_| SandboxError::Setup)?,
            // Landlock port rules cover TCP only: deny MPTCP and SCTP, which would bypass them.
            // shortcut: UDP stays open for DNS; close it when lookups go through a proxy.
            SeccompRule::new(vec![
                condition(1, SeccompCmpOp::MaskedEq(0xf), libc::SOCK_STREAM as u64)?,
                condition(2, SeccompCmpOp::Ne, 0)?,
                condition(2, SeccompCmpOp::Ne, libc::IPPROTO_TCP as u64)?,
            ])
            .map_err(|_| SandboxError::Setup)?,
            SeccompRule::new(vec![condition(
                1,
                SeccompCmpOp::MaskedEq(0xf),
                libc::SOCK_SEQPACKET as u64,
            )?])
            .map_err(|_| SandboxError::Setup)?,
        ],
    );
    let namespace_flags = [
        libc::CLONE_NEWUSER,
        libc::CLONE_NEWNET,
        libc::CLONE_NEWNS,
        libc::CLONE_NEWPID,
        libc::CLONE_NEWUTS,
        libc::CLONE_NEWIPC,
        libc::CLONE_NEWCGROUP,
    ];
    let clone_rules = namespace_flags
        .into_iter()
        .map(|flag| {
            SeccompRule::new(vec![condition(
                0,
                SeccompCmpOp::MaskedEq(flag as u64),
                flag as u64,
            )?])
            .map_err(|_| SandboxError::Setup)
        })
        .collect::<Result<Vec<_>>>()?;
    rules.insert(libc::SYS_clone, clone_rules);
    install_filter(rules, libc::EPERM as u32)?;
    // libc and Node may fall back to clone when clone3 is unavailable. Its flags live
    // behind a pointer, which classic seccomp cannot validate, so never permit clone3.
    install_filter(
        [(libc::SYS_clone3, Vec::new())].into_iter().collect(),
        libc::ENOSYS as u32,
    )
}

fn landlock(paths: &ProfilePaths) -> Result<()> {
    let abi = ABI::V6;
    let mut rules = Ruleset::default()
        .set_compatibility(CompatLevel::HardRequirement)
        .handle_access(AccessFs::from_all(abi))
        .map_err(|_| SandboxError::Unavailable)?
        .handle_access(AccessNet::from_all(ABI::V4))
        .map_err(|_| SandboxError::Unavailable)?
        .scope(Scope::Signal | Scope::AbstractUnixSocket)
        .map_err(|_| SandboxError::Unavailable)?
        .create()
        .map_err(|_| SandboxError::Unavailable)?;
    for name in [
        "/usr",
        "/bin",
        "/lib",
        "/lib64",
        "/etc/ld.so.cache",
        "/etc/ssl/certs",
        "/etc/ssl/cert.pem",
        // Pinned Node/OpenSSL startup fails with exit 13 when this exact file is denied.
        "/etc/ssl/openssl.cnf",
        "/etc/pki/tls/certs",
        "/etc/resolv.conf",
        "/etc/hosts",
        "/etc/nsswitch.conf",
        "/etc/gai.conf",
        "/etc/localtime",
        "/dev/urandom",
        "/dev/random",
        "/dev/zero",
    ] {
        let metadata = match fs::metadata(name) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(_) => return Err(SandboxError::Unavailable),
        };
        // This compatibility exception must never turn into a directory/subtree grant.
        if name == "/etc/ssl/openssl.cnf" && !metadata.is_file() {
            return Err(SandboxError::Unavailable);
        }
        // HardRequirement does not silently trim directory-only rights on file rules.
        let rights = if metadata.is_dir() {
            AccessFs::from_read(abi)
        } else {
            AccessFs::ReadFile.into()
        };
        rules = rules
            .add_rule(PathBeneath::new(
                PathFd::new(name).map_err(|_| SandboxError::Unavailable)?,
                rights,
            ))
            .map_err(|_| SandboxError::Unavailable)?;
    }
    for path in [&paths.home, &paths.config, &paths.workspace] {
        rules = rules
            .add_rule(PathBeneath::new(
                PathFd::new(path).map_err(|_| SandboxError::Unavailable)?,
                AccessFs::from_all(abi),
            ))
            .map_err(|_| SandboxError::Unavailable)?;
    }
    // The pinned Claude/Bun runtime requires its own mappings during startup. Bind the rule
    // to this exact procfs file before exec, which preserves the PID. This grants no directory,
    // environment or process-memory access, and no mappings for subsequently forked children.
    let own_maps = format!("/proc/{}/maps", std::process::id());
    rules = rules
        .add_rule(PathBeneath::new(
            PathFd::new(own_maps).map_err(|_| SandboxError::Unavailable)?,
            AccessFs::ReadFile,
        ))
        .map_err(|_| SandboxError::Unavailable)?;
    rules = rules
        .add_rule(PathBeneath::new(
            PathFd::new("/dev/null").map_err(|_| SandboxError::Unavailable)?,
            AccessFs::ReadFile | AccessFs::WriteFile,
        ))
        .map_err(|_| SandboxError::Unavailable)?;
    rules = rules
        .add_rule(NetPort::new(443, AccessNet::ConnectTcp))
        .map_err(|_| SandboxError::Unavailable)?;
    let status = rules
        .restrict_self()
        .map_err(|_| SandboxError::Unavailable)?;
    if status.ruleset != RulesetStatus::FullyEnforced || !status.no_new_privs {
        return Err(SandboxError::Unavailable);
    }
    Ok(())
}

fn close_inherited_fds() -> Result<()> {
    // The executable has no threads and no owned non-stdio FDs at this point. Collect
    // first, then drop read_dir's own FD before closing inherited descriptors.
    let descriptors = fs::read_dir("/proc/self/fd")
        .map_err(|_| SandboxError::Unavailable)?
        .map(|entry| {
            entry
                .map_err(|_| SandboxError::Unavailable)
                .and_then(|entry| {
                    entry
                        .file_name()
                        .to_str()
                        .and_then(|value| value.parse::<i32>().ok())
                        .ok_or(SandboxError::Unavailable)
                })
        })
        .collect::<Result<Vec<_>>>()?;
    for descriptor in descriptors.into_iter().filter(|descriptor| *descriptor > 2) {
        match close(descriptor) {
            Ok(()) | Err(Errno::EBADF) => {}
            Err(_) => return Err(SandboxError::Unavailable),
        }
    }
    Ok(())
}

fn enforce(paths: &ProfilePaths) -> Result<()> {
    // RLIMIT_NPROC does not constrain privileged root. Never claim that resource
    // policy was enforced for a privileged process; deployment must select a PUID.
    if geteuid().is_root() {
        return Err(SandboxError::Unavailable);
    }
    close_inherited_fds()?;
    limits()?;
    seccomp()?;
    landlock(paths)
}

fn executable(driver: &str) -> Result<PathBuf> {
    if driver == "botbook-acp-agent" {
        return acp_executable();
    }
    for prefix in ["/usr/local/bin", "/usr/bin"] {
        let path = Path::new(prefix).join(driver);
        if let Ok(target) = path.canonicalize() {
            if !target.starts_with("/usr") {
                return Err(SandboxError::Driver);
            }
            let metadata = fs::metadata(&target).map_err(|_| SandboxError::Driver)?;
            if metadata.is_file()
                && metadata.permissions().mode() & 0o111 != 0
                && metadata.permissions().mode() & 0o022 == 0
            {
                return Ok(path);
            }
        }
    }
    Err(SandboxError::Driver)
}

/// Only the operator-installed, root-owned ACP v1 agent identity is accepted. Tenant APIs cannot
/// choose a path or argv, and symlinks are rejected so this exact basename cannot be redirected.
fn acp_executable() -> Result<PathBuf> {
    validate_acp_executable(Path::new("/usr/local/bin/botbook-acp-agent"), true)
}

fn validate_acp_executable(path: &Path, require_root: bool) -> Result<PathBuf> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let bin = path.parent().ok_or(SandboxError::Driver)?;
    let local = bin.parent().ok_or(SandboxError::Driver)?;
    let usr = local.parent().ok_or(SandboxError::Driver)?;
    if require_root
        && [usr, local, bin]
            != [
                Path::new("/usr"),
                Path::new("/usr/local"),
                Path::new("/usr/local/bin"),
            ]
    {
        return Err(SandboxError::Driver);
    }
    for directory in [usr, local, bin] {
        let metadata = fs::symlink_metadata(directory).map_err(|_| SandboxError::Driver)?;
        if metadata.file_type().is_symlink()
            || !metadata.is_dir()
            || metadata.permissions().mode() & 0o022 != 0
            || (require_root && metadata.uid() != 0)
            || fs::canonicalize(directory).map_err(|_| SandboxError::Driver)? != directory
        {
            return Err(SandboxError::Driver);
        }
    }
    let metadata = fs::symlink_metadata(path).map_err(|_| SandboxError::Driver)?;
    if metadata.file_type().is_symlink()
        || !metadata.is_file()
        || metadata.permissions().mode() & 0o111 == 0
        || metadata.permissions().mode() & 0o022 != 0
        || (require_root && metadata.uid() != 0)
        || fs::canonicalize(path).map_err(|_| SandboxError::Driver)? != path
    {
        return Err(SandboxError::Driver);
    }
    Ok(path.to_owned())
}

pub fn check_acp_executable() -> Result<()> {
    acp_executable().map(|_| ())
}

pub fn launch(request: Launch) -> Result<()> {
    if request.driver == "botbook-acp-agent"
        && request.arguments.as_slice() != [std::ffi::OsString::from("--stdio")]
    {
        return Err(SandboxError::InvalidInput);
    }
    let paths = ProfilePaths::validate(
        request.paths.home,
        request.paths.config,
        request.paths.workspace,
    )?;
    if !matches!(
        request.driver.as_str(),
        "claude" | "codex" | "agy" | "botbook-acp-agent"
    ) {
        return Err(SandboxError::InvalidInput);
    }
    let program = executable(&request.driver)?;
    let temporary = paths.workspace.join("tmp");
    if !temporary.is_dir()
        || fs::symlink_metadata(&temporary)
            .map_err(|_| SandboxError::Setup)?
            .file_type()
            .is_symlink()
    {
        return Err(SandboxError::Setup);
    }
    let mut command = Command::new(program);
    command
        .args(request.arguments)
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .env("HOME", &paths.home)
        .env("XDG_CONFIG_HOME", &paths.config)
        .env("TMPDIR", temporary)
        .env("DISABLE_TELEMETRY", "1")
        .env("DISABLE_ERROR_REPORTING", "1")
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .current_dir(&paths.workspace)
        .env(
            match request.driver.as_str() {
                "claude" => "CLAUDE_CONFIG_DIR",
                "agy" => "AGY_CONFIG_DIR",
                _ => "CODEX_HOME",
            },
            &paths.config,
        );
    for key in ["LANG", "LC_ALL", "TERM", "TZ"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    enforce(&paths)?;
    // exec preserves PID and the process group established by the supervising parent.
    let _error = command.exec();
    Err(SandboxError::Driver)
}

fn fixture_paths(root: &Path) -> Result<ProfilePaths> {
    let base = root.join("organizations/11111111-1111-4111-8111-111111111111/profiles/22222222-2222-4222-8222-222222222222");
    ProfilePaths::validate(
        base.join("home"),
        base.join("config"),
        base.join("workspace"),
    )
}

pub fn probe() -> Result<()> {
    let temporary = tempfile::tempdir().map_err(|_| SandboxError::Setup)?;
    let root = temporary
        .path()
        .canonicalize()
        .map_err(|_| SandboxError::Setup)?;
    let base = root.join("organizations/11111111-1111-4111-8111-111111111111/profiles/22222222-2222-4222-8222-222222222222");
    for name in ["home", "config", "workspace"] {
        fs::create_dir_all(base.join(name)).map_err(|_| SandboxError::Setup)?;
    }
    let paths = fixture_paths(&root)?;
    fs::write(root.join("vault.key"), "synthetic probe secret").map_err(|_| SandboxError::Setup)?;
    fs::create_dir_all(base.with_file_name("33333333-3333-4333-8333-333333333333"))
        .map_err(|_| SandboxError::Setup)?;
    let other = base
        .with_file_name("33333333-3333-4333-8333-333333333333")
        .join("secret");
    fs::write(&other, "synthetic other profile").map_err(|_| SandboxError::Setup)?;
    std::os::unix::fs::symlink(root.join("vault.key"), paths.workspace.join("escape-link"))
        .map_err(|_| SandboxError::Setup)?;
    // Kept in the unrestricted parent: sandboxed pairs must never reach this pathname listener.
    let ipc_listener =
        UnixListener::bind(root.join("ipc-stream")).map_err(|_| SandboxError::Setup)?;
    ipc_listener
        .set_nonblocking(true)
        .map_err(|_| SandboxError::Setup)?;
    let status = Command::new(std::env::current_exe().map_err(|_| SandboxError::Setup)?)
        .arg("--probe-child")
        .arg(&root)
        .env_clear()
        .current_dir(&paths.workspace)
        .stdin(Stdio::null())
        .status()
        .map_err(|_| SandboxError::Setup)?;
    match status.code() {
        Some(0) => match ipc_listener.accept() {
            Err(error) if error.kind() == ErrorKind::WouldBlock => Ok(()),
            _ => Err(SandboxError::Probe),
        },
        Some(2) => Err(SandboxError::Unavailable),
        _ => Err(SandboxError::Probe),
    }
}

fn denied<T>(result: std::io::Result<T>) -> Result<()> {
    if matches!(result, Err(error) if error.kind() == ErrorKind::PermissionDenied) {
        Ok(())
    } else {
        Err(SandboxError::Probe)
    }
}

/// Fixed kernel regression checks, also exercised without Landlock by the Linux unit test.
/// Paths are synthetic fixture paths; no user-selected endpoint or provider is contacted.
fn probe_stream_pair_boundaries(root: &Path, rebind_root: &Path) -> Result<()> {
    use nix::sys::socket::{Backlog, MsgFlags, UnixAddr, bind, connect, listen, sendto};
    use std::{
        io::{Read, Write},
        net::Shutdown,
        os::fd::AsRawFd,
    };
    let external = UnixAddr::new(&root.join("ipc-stream")).map_err(|_| SandboxError::Probe)?;
    for phase in 0..5 {
        let (mut stream, mut peer) = UnixStream::pair().map_err(|_| SandboxError::Probe)?;
        stream
            .set_nonblocking(true)
            .map_err(|_| SandboxError::Probe)?;
        peer.set_nonblocking(true)
            .map_err(|_| SandboxError::Probe)?;
        stream.write_all(b"x").map_err(|_| SandboxError::Probe)?;
        let mut message = [0u8; 1];
        peer.read_exact(&mut message)
            .map_err(|_| SandboxError::Probe)?;
        if message != *b"x" {
            return Err(SandboxError::Probe);
        }
        if matches!(phase, 1 | 4) {
            stream
                .shutdown(Shutdown::Both)
                .map_err(|_| SandboxError::Probe)?;
        }
        if phase == 2 {
            peer.shutdown(Shutdown::Both)
                .map_err(|_| SandboxError::Probe)?;
        }
        let peer = if matches!(phase, 3 | 4) {
            drop(peer);
            None
        } else {
            Some(peer)
        };
        let unspecified = libc::sockaddr {
            sa_family: libc::AF_UNSPEC as libc::sa_family_t,
            sa_data: [0; 14],
        };
        // SAFETY: stream owns a live fd; unspecified is fully initialized and remains alive for
        // this synchronous call, and the supplied size exactly matches the pointed-to sockaddr.
        // The Linux unit test and fixed enforcement probe require this disconnect to fail.
        let disconnected = unsafe {
            libc::connect(
                stream.as_raw_fd(),
                &unspecified,
                std::mem::size_of_val(&unspecified) as libc::socklen_t,
            )
        };
        if disconnected != -1
            || Errno::last() != Errno::EINVAL
            || connect(stream.as_raw_fd(), &external) != Err(Errno::EISCONN)
            || sendto(stream.as_raw_fd(), b"x", &external, MsgFlags::MSG_NOSIGNAL)
                != Err(Errno::EISCONN)
        {
            return Err(SandboxError::Probe);
        }
        // A connected pair may acquire a name, but must never become a listener. Relative names
        // keep probe paths below UNIX's path-length limit inside the selected profile workspace.
        let rebound = UnixAddr::new(&rebind_root.join(format!("ipc-rebound-{phase}")))
            .map_err(|_| SandboxError::Probe)?;
        bind(stream.as_raw_fd(), &rebound).map_err(|_| SandboxError::Probe)?;
        if listen(&stream, Backlog::new(1).map_err(|_| SandboxError::Probe)?) != Err(Errno::EINVAL)
        {
            return Err(SandboxError::Probe);
        }
        drop(peer);
    }
    Ok(())
}

fn probe_anonymous_ipc(root: &Path, rebind_root: &Path) -> Result<()> {
    use nix::sys::socket::{AddressFamily, SockFlag, SockProtocol, SockType, socket, socketpair};
    if !matches!(
        socket(
            AddressFamily::Unix,
            SockType::Stream,
            SockFlag::empty(),
            None
        ),
        Err(Errno::EPERM)
    ) {
        return Err(SandboxError::Probe);
    }
    for kind in [SockType::Datagram, SockType::SeqPacket] {
        if !matches!(
            socketpair(AddressFamily::Unix, kind, None, SockFlag::empty()),
            Err(Errno::EPERM)
        ) {
            return Err(SandboxError::Probe);
        }
    }
    if !matches!(
        socketpair(
            AddressFamily::Inet,
            SockType::Stream,
            None,
            SockFlag::empty()
        ),
        Err(Errno::EPERM)
    ) || !matches!(
        socketpair(
            AddressFamily::Unix,
            SockType::Stream,
            Some(SockProtocol::Tcp),
            SockFlag::empty()
        ),
        Err(Errno::EPERM)
    ) {
        return Err(SandboxError::Probe);
    }
    for flags in [
        SockFlag::empty(),
        SockFlag::SOCK_CLOEXEC,
        SockFlag::SOCK_NONBLOCK,
        SockFlag::SOCK_CLOEXEC | SockFlag::SOCK_NONBLOCK,
    ] {
        let _pair = socketpair(AddressFamily::Unix, SockType::Stream, None, flags)
            .map_err(|_| SandboxError::Probe)?;
    }
    probe_stream_pair_boundaries(root, rebind_root)
}

pub fn probe_child(root: &Path) -> Result<()> {
    let paths = fixture_paths(root)?;
    let parent = nix::unistd::getppid();
    let other = paths
        .home
        .parent()
        .ok_or(SandboxError::Probe)?
        .with_file_name("33333333-3333-4333-8333-333333333333")
        .join("secret");
    enforce(&paths)?;
    for directory in [&paths.home, &paths.config, &paths.workspace] {
        let file = directory.join("sandbox-probe");
        fs::write(&file, "allowed").map_err(|_| SandboxError::Probe)?;
        if fs::read(&file).map_err(|_| SandboxError::Probe)? != b"allowed" {
            return Err(SandboxError::Probe);
        }
    }
    denied(fs::read(root.join("vault.key")))?;
    denied(fs::write(root.join("escape"), "forbidden"))?;
    denied(fs::read(other))?;
    denied(fs::read(paths.workspace.join("escape-link")))?;
    denied(fs::read("/etc/passwd"))?;
    denied(fs::read("/etc/group"))?;
    denied(fs::read_dir("/etc/ssl"))?;
    if fs::metadata("/etc/ssl/openssl.cnf").is_ok() {
        // Open only: prove readability without copying host configuration into probe output.
        drop(fs::File::open("/etc/ssl/openssl.cnf").map_err(|_| SandboxError::Probe)?);
        denied(
            fs::OpenOptions::new()
                .write(true)
                .open("/etc/ssl/openssl.cnf"),
        )?;
    }
    if fs::read("/proc/self/maps")
        .map_err(|_| SandboxError::Probe)?
        .is_empty()
    {
        return Err(SandboxError::Probe);
    }
    denied(fs::File::open("/proc/self/environ"))?;
    denied(fs::File::open("/proc/self/mem"))?;
    denied(fs::File::open(format!("/proc/{parent}/maps")))?;
    denied(fs::File::open(format!("/proc/{parent}/environ")))?;
    probe_anonymous_ipc(root, Path::new("."))?;
    let blocked: SocketAddr = "127.0.0.1:9".parse().map_err(|_| SandboxError::Probe)?;
    denied(TcpStream::connect_timeout(&blocked, Duration::from_secs(1)))?;
    denied(TcpListener::bind("127.0.0.1:0"))?;
    let allowed: SocketAddr = "127.0.0.1:443".parse().map_err(|_| SandboxError::Probe)?;
    match TcpStream::connect_timeout(&allowed, Duration::from_secs(1)) {
        Ok(_) => {}
        Err(error) if error.kind() == ErrorKind::ConnectionRefused => {}
        Err(_) => return Err(SandboxError::Probe),
    }
    if setpgid(Pid::from_raw(0), Pid::from_raw(0)) != Err(Errno::EPERM)
        || setsid() != Err(Errno::EPERM)
    {
        return Err(SandboxError::Probe);
    }
    // Fixed self-test command only. Inherited Landlock must survive both fork and exec.
    let child = Command::new("/bin/sh")
        .args([
            "-c",
            "if /bin/cat /etc/passwd >/dev/null 2>&1; then exit 1; fi; if /bin/cat \"$1\" >/dev/null 2>&1; then exit 1; fi; if /bin/cat /proc/self/maps >/dev/null 2>&1; then exit 1; fi; printf inherited > \"$2\"",
            "sandbox-probe",
        ])
        .arg(root.join("vault.key"))
        .arg(paths.workspace.join("inherited"))
        .env_clear()
        .stdin(Stdio::null())
        .status()
        .map_err(|_| SandboxError::Probe)?;
    if !child.success()
        || fs::read(paths.workspace.join("inherited")).map_err(|_| SandboxError::Probe)?
            != b"inherited"
    {
        return Err(SandboxError::Probe);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connected_stream_pairs_cannot_reach_a_pathname_listener_in_any_shutdown_state() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let listener = UnixListener::bind(root.join("ipc-stream")).unwrap();
        listener.set_nonblocking(true).unwrap();
        probe_stream_pair_boundaries(&root, &root).unwrap();
        assert!(matches!(listener.accept(), Err(error) if error.kind() == ErrorKind::WouldBlock));
    }

    #[test]
    fn actual_seccomp_filter_allows_only_connected_stream_pairs_and_the_known_flags() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let listener = UnixListener::bind(root.join("ipc-stream")).unwrap();
        listener.set_nonblocking(true).unwrap();
        // The filter is confined to this test thread; no Landlock availability is assumed.
        seccomp().unwrap();
        probe_anonymous_ipc(&root, &root).unwrap();
        assert!(matches!(listener.accept(), Err(error) if error.kind() == ErrorKind::WouldBlock));
    }

    #[test]
    fn acp_identity_requires_regular_executable_without_symlinks_or_write_access() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let temporary = tempfile::tempdir().unwrap();
        let bin = temporary.path().join("usr/local/bin");
        fs::create_dir_all(&bin).unwrap();
        for directory in [
            temporary.path().join("usr"),
            temporary.path().join("usr/local"),
            bin.clone(),
        ] {
            fs::set_permissions(directory, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let executable = bin.join("botbook-acp-agent");
        fs::write(&executable, b"fixture").unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            validate_acp_executable(&executable, false).unwrap(),
            executable
        );
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o775)).unwrap();
        assert!(validate_acp_executable(&executable, false).is_err());
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o777)).unwrap();
        assert!(validate_acp_executable(&executable, false).is_err());
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o775)).unwrap();
        assert!(validate_acp_executable(&executable, false).is_err());
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
        let local = temporary.path().join("usr/local");
        fs::set_permissions(&local, fs::Permissions::from_mode(0o775)).unwrap();
        assert!(validate_acp_executable(&executable, false).is_err());
        fs::set_permissions(&local, fs::Permissions::from_mode(0o755)).unwrap();
        let link = temporary.path().join("acp-link");
        symlink(&executable, &link).unwrap();
        assert!(validate_acp_executable(&link, false).is_err());
        assert!(validate_acp_executable(&bin, false).is_err());
    }
}
