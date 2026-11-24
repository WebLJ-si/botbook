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
    os::unix::{fs::PermissionsExt, process::CommandExt},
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
    // ABI6 does not mediate pathname UNIX sockets. Permit only ordinary IP sockets;
    // socketpair is denied as a datagram pair could be reconnected to an external socket.
    rules.insert(libc::SYS_socketpair, Vec::new());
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

pub fn launch(request: Launch) -> Result<()> {
    let paths = ProfilePaths::validate(
        request.paths.home,
        request.paths.config,
        request.paths.workspace,
    )?;
    if !matches!(request.driver.as_str(), "claude" | "codex") {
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
            if request.driver == "claude" {
                "CLAUDE_CONFIG_DIR"
            } else {
                "CODEX_HOME"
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
    let status = Command::new(std::env::current_exe().map_err(|_| SandboxError::Setup)?)
        .arg("--probe-child")
        .arg(&root)
        .env_clear()
        .stdin(Stdio::null())
        .status()
        .map_err(|_| SandboxError::Setup)?;
    match status.code() {
        Some(0) => Ok(()),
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
