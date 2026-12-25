//! Short-lived, owner-bound CLI login sessions. Provider output is never an API transcript.
//!
//! Codex protocol: openai/codex rust-v0.146.0, login/src/device_code_auth.rs.
//! Claude manual stdin flow: https://code.claude.com/docs/en/troubleshoot-install
//! (OAuth login fails in WSL2, SSH, or containers). Isolated 2.1.220 --help confirms
//! auth login --claudeai. Actual provider login and callback/UNIX IPC compatibility
//! under the production sandbox COULD NOT TEST; a failed CLI remains unavailable.
use crate::cli_runner::CliRunner;
use botbook_core::{DriverKind, Error, Result, Secret, Uuid};
use serde::Serialize;
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const TTL: Duration = Duration::from_secs(600);
const MAX_LINE: usize = 8192;
const MAX_STREAM: usize = 65536;
/// Lines buffered between the pipe readers and the worker; a fast burst must not fail the login.
const LINE_QUEUE: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    Starting,
    Waiting,
    Exchanging,
    Completed,
    Failed,
    Cancelled,
    Expired,
}

impl ConnectionState {
    fn terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Failed | Self::Cancelled | Self::Expired
        )
    }
}

/// Intentionally no Debug: the URL and one-time code are delivered only to the owning user.
#[derive(Clone, Serialize)]
pub struct ConnectionView {
    pub id: Uuid,
    pub profile_id: Uuid,
    pub provider: DriverKind,
    pub state: ConnectionState,
    pub expires_at: u64,
    pub auth_url: Option<String>,
    pub user_code: Option<String>,
    pub error: Option<&'static str>,
    /// Redacted explanation from the runtime, for the profile owner.
    pub detail: Option<String>,
}

struct Shared {
    view: Mutex<ConnectionView>,
    cancelled: AtomicBool,
    submission: Mutex<Option<Secret>>,
}

struct Session {
    org: Uuid,
    user: Uuid,
    profile: Uuid,
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

#[derive(Default)]
struct Inner {
    closing: bool,
    sessions: HashMap<Uuid, Session>,
}

#[cfg(unix)]
impl Inner {
    /// Prunes finished sessions, then rejects a closing manager or a second login for the same
    /// organization and profile, or a third session overall.
    fn admit(&mut self, org: Uuid, profile: Uuid) -> Result<()> {
        if self.closing {
            return Err(Error::DriverUnavailable);
        }
        let finished = self
            .sessions
            .iter()
            .filter_map(|(id, session)| {
                session
                    .shared
                    .view
                    .lock()
                    .ok()
                    .filter(|view| view.state.terminal())
                    .map(|_| *id)
            })
            .collect::<Vec<_>>();
        for id in finished {
            if let Some(mut session) = self.sessions.remove(&id)
                && let Some(worker) = session.worker.take()
            {
                worker.join().map_err(|_| Error::Storage)?;
            }
        }
        if self.sessions.len() >= 2
            || self
                .sessions
                .values()
                .any(|session| session.org == org && session.profile == profile)
        {
            return Err(Error::Conflict);
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct CliConnections {
    inner: Mutex<Inner>,
}

impl CliConnections {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn start(
        &self,
        org: Uuid,
        user: Uuid,
        profile: Uuid,
        runner: CliRunner,
    ) -> Result<ConnectionView> {
        self.start_with_ttl(org, user, profile, runner, TTL)
    }

    fn start_with_ttl(
        &self,
        org: Uuid,
        user: Uuid,
        profile: Uuid,
        runner: CliRunner,
        ttl: Duration,
    ) -> Result<ConnectionView> {
        #[cfg(not(unix))]
        {
            let _ = (org, user, profile, runner, ttl);
            Err(Error::DriverUnavailable)
        }
        #[cfg(unix)]
        {
            self.inner
                .lock()
                .map_err(|_| Error::Storage)?
                .admit(org, profile)?;
            // Preserve existing credentials. Codex device login clears prior authentication.
            // This also verifies the pinned CLI version through the mandatory helper. It can
            // take up to 20 s, so the manager lock is not held here; admit runs again below.
            if runner.check_status()?.logged_in {
                return Err(Error::Conflict);
            }
            let mut inner = self.inner.lock().map_err(|_| Error::Storage)?;
            inner.admit(org, profile)?;
            let provider = runner.kind();
            let mut command = runner.helper_command()?;
            match provider {
                DriverKind::CodexCli => {
                    command.args([
                        "-c",
                        "cli_auth_credentials_store=\"file\"",
                        "login",
                        "--device-auth",
                    ]);
                }
                DriverKind::ClaudeCli => {
                    command.args([
                        "--safe-mode",
                        "--setting-sources",
                        "",
                        "auth",
                        "login",
                        "--claudeai",
                    ]);
                }
                DriverKind::AntigravityCli => {
                    command.args(["auth", "login"]);
                }
                DriverKind::Mock | DriverKind::OpenAiEndpoint | DriverKind::Acp => {
                    return Err(Error::DriverUnavailable);
                }
            }
            let now = Instant::now();
            let view = ConnectionView {
                id: Uuid::new_v4(),
                profile_id: profile,
                provider,
                state: ConnectionState::Starting,
                expires_at: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(|_| Error::Storage)?
                    .as_secs()
                    + ttl.as_secs(),
                auth_url: None,
                user_code: None,
                error: None,
                detail: None,
            };
            let shared = Arc::new(Shared {
                view: Mutex::new(view.clone()),
                cancelled: AtomicBool::new(false),
                submission: Mutex::new(None),
            });
            let process = supervised::Process::spawn(&mut command)?;
            let state = shared.clone();
            // If spawning the worker fails, Process::drop still kills/reaps the auth process.
            let worker = std::thread::Builder::new()
                .name("profile-login".into())
                .spawn(move || {
                    // Retain the runtime's per-profile lease through process cleanup.
                    let _runner = runner;
                    supervised::run(process, state, provider, now + ttl);
                })
                .map_err(|_| Error::DriverUnavailable)?;
            inner.sessions.insert(
                view.id,
                Session {
                    org,
                    user,
                    profile,
                    shared,
                    worker: Some(worker),
                },
            );
            Ok(view)
        }
    }

    fn session(&self, org: Uuid, user: Uuid, profile: Uuid, id: Uuid) -> Result<Arc<Shared>> {
        let inner = self.inner.lock().map_err(|_| Error::Storage)?;
        let session = inner
            .sessions
            .get(&id)
            .filter(|session| {
                session.org == org && session.user == user && session.profile == profile
            })
            .ok_or(Error::NotFound)?;
        Ok(session.shared.clone())
    }

    pub fn view(&self, org: Uuid, user: Uuid, profile: Uuid, id: Uuid) -> Result<ConnectionView> {
        let session = self.session(org, user, profile, id)?;
        let view = session.view.lock().map_err(|_| Error::Storage)?.clone();
        Ok(view)
    }

    pub fn submit(
        &self,
        org: Uuid,
        user: Uuid,
        profile: Uuid,
        id: Uuid,
        code: &Secret,
    ) -> Result<ConnectionView> {
        let session = self.session(org, user, profile, id)?;
        let mut view = session.view.lock().map_err(|_| Error::Storage)?;
        if view.provider != DriverKind::ClaudeCli
            || view.state != ConnectionState::Waiting
            || session.cancelled.load(Ordering::Acquire)
        {
            return Err(Error::Conflict);
        }
        // Claude documents a complete pasted code including '#'. No newline/control
        // or shell/terminal syntax enters stdin. Submission is one-shot and never echoed.
        let value = code.expose();
        if value.len() > 2048
            || value.split('#').count() != 2
            || value.split('#').any(|part| {
                part.len() < 12
                    || !part
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            })
        {
            return Err(Error::InvalidInput);
        }
        *session.submission.lock().map_err(|_| Error::Storage)? = Some(code.clone());
        view.state = ConnectionState::Exchanging;
        view.auth_url = None;
        Ok(view.clone())
    }

    pub fn cancel(&self, org: Uuid, user: Uuid, profile: Uuid, id: Uuid) -> Result<ConnectionView> {
        let (worker, shared) = {
            let mut inner = self.inner.lock().map_err(|_| Error::Storage)?;
            let session = inner
                .sessions
                .get_mut(&id)
                .filter(|session| {
                    session.org == org && session.user == user && session.profile == profile
                })
                .ok_or(Error::NotFound)?;
            if session
                .shared
                .view
                .lock()
                .map_err(|_| Error::Storage)?
                .state
                .terminal()
                || session.shared.cancelled.swap(true, Ordering::AcqRel)
            {
                return Err(Error::Conflict);
            }
            (session.worker.take(), session.shared.clone())
        };
        if let Some(worker) = worker {
            worker.join().map_err(|_| Error::Storage)?;
        }
        let view = shared.view.lock().map_err(|_| Error::Storage)?.clone();
        Ok(view)
    }

    /// Close starts under the same lock before requesting cancellation and joining jobs.
    pub fn shutdown(&self) -> Result<()> {
        let sessions = {
            let mut inner = self.inner.lock().map_err(|_| Error::Storage)?;
            inner.closing = true;
            for session in inner.sessions.values() {
                session.shared.cancelled.store(true, Ordering::Release);
            }
            inner
                .sessions
                .drain()
                .map(|(_, session)| session)
                .collect::<Vec<_>>()
        };
        let mut failed = false;
        for mut session in sessions {
            if let Some(worker) = session.worker.take() {
                failed |= worker.join().is_err();
            }
        }
        if failed { Err(Error::Storage) } else { Ok(()) }
    }
}

impl Drop for CliConnections {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

struct Prompt {
    kind: DriverKind,
    url: Option<String>,
    code: Option<String>,
    next_code: bool,
}

fn plain_line(bytes: &[u8]) -> Result<String> {
    let input = std::str::from_utf8(bytes).map_err(|_| Error::DriverUnavailable)?;
    let mut output = String::new();
    let mut chars = input.chars();
    while let Some(character) = chars.next() {
        if character == '\x1b' {
            if chars.next() != Some('[') {
                return Err(Error::DriverUnavailable);
            }
            let mut length = 0;
            loop {
                let next = chars.next().ok_or(Error::DriverUnavailable)?;
                if next == 'm' {
                    break;
                }
                if !next.is_ascii_digit() && next != ';' {
                    return Err(Error::DriverUnavailable);
                }
                length += 1;
                if length > 20 {
                    return Err(Error::DriverUnavailable);
                }
            }
        } else if character.is_control() && !matches!(character, '\n' | '\r' | '\t') {
            return Err(Error::DriverUnavailable);
        } else {
            output.push(character);
        }
    }
    Ok(output.trim().to_owned())
}

fn claude_url(value: &str) -> bool {
    let Ok(url) = url::Url::parse(value) else {
        return false;
    };
    if value.len() > MAX_LINE
        || url.scheme() != "https"
        || url.host_str() != Some("claude.ai")
        || url.path() != "/oauth/authorize"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.fragment().is_some()
    {
        return false;
    }
    let mut query = HashMap::new();
    for (key, value) in url.query_pairs() {
        if !matches!(
            key.as_ref(),
            "code"
                | "client_id"
                | "response_type"
                | "redirect_uri"
                | "scope"
                | "code_challenge"
                | "code_challenge_method"
                | "state"
        ) || query.insert(key.into_owned(), value.into_owned()).is_some()
        {
            return false;
        }
    }
    let value = |key: &str| query.get(key).map(String::as_str);
    let redirect = matches!(
        value("redirect_uri"),
        Some(
            "https://platform.claude.com/oauth/code/callback"
                | "https://console.anthropic.com/oauth/code/callback"
        )
    );
    let opaque = |key: &str| {
        value(key).is_some_and(|text| {
            (16..=256).contains(&text.len())
                && text
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
    };
    redirect
        && value("response_type") == Some("code")
        && value("code") == Some("true")
        && value("code_challenge_method") == Some("S256")
        && opaque("state")
        && opaque("code_challenge")
        && value("client_id").is_some_and(|id| Uuid::parse_str(id).is_ok())
        && value("scope").is_some_and(|scope| {
            scope.len() <= 512
                && scope.split_whitespace().all(|part| {
                    part.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'_' | b'-')
                    })
                })
        })
}

fn antigravity_url(value: &str) -> bool {
    let Ok(url) = url::Url::parse(value) else {
        return false;
    };
    value.len() <= MAX_LINE
        && url.scheme() == "https"
        && matches!(
            url.host_str(),
            Some("accounts.google.com" | "antigravity.google")
        )
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.fragment().is_none()
}

impl Prompt {
    fn push(&mut self, bytes: &[u8]) -> Result<()> {
        let line = plain_line(bytes)?;
        match self.kind {
            DriverKind::CodexCli => {
                if line == "https://auth.openai.com/codex/device" {
                    self.url = Some(line.clone());
                }
                if line.starts_with("2. Enter this one-time code ") {
                    self.next_code = true;
                } else if self.next_code
                    && (6..=32).contains(&line.len())
                    && line.bytes().all(|byte| {
                        byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'-'
                    })
                    && line.contains('-')
                {
                    if self.code.as_ref().is_some_and(|code| *code != line) {
                        return Err(Error::DriverUnavailable);
                    }
                    self.code = Some(line);
                    self.next_code = false;
                }
            }
            DriverKind::ClaudeCli => {
                for candidate in line
                    .split_whitespace()
                    .filter(|word| word.starts_with("https://"))
                {
                    if claude_url(candidate) {
                        if self.url.as_deref().is_some_and(|url| url != candidate) {
                            return Err(Error::DriverUnavailable);
                        }
                        self.url = Some(candidate.to_owned());
                    }
                }
            }
            DriverKind::AntigravityCli => {
                for candidate in line
                    .split_whitespace()
                    .filter(|word| word.starts_with("https://"))
                {
                    if antigravity_url(candidate) {
                        if self.url.as_deref().is_some_and(|url| url != candidate) {
                            return Err(Error::DriverUnavailable);
                        }
                        self.url = Some(candidate.to_owned());
                    }
                }
            }
            DriverKind::Mock | DriverKind::OpenAiEndpoint | DriverKind::Acp => {
                return Err(Error::DriverUnavailable);
            }
        }
        Ok(())
    }

    fn ready(&self) -> bool {
        self.url.is_some()
            && (matches!(
                self.kind,
                DriverKind::ClaudeCli | DriverKind::AntigravityCli
            ) || self.code.is_some())
    }
}

#[cfg(unix)]
mod supervised {
    use super::*;
    use nix::{
        sys::signal::{Signal, killpg},
        unistd::Pid,
    };
    use std::{
        io::{BufRead, BufReader, Read, Write},
        process::{Child, Command},
        sync::mpsc::{self, Receiver, SyncSender},
    };

    pub(super) struct Process {
        child: Child,
        group: Pid,
        readers: Vec<JoinHandle<()>>,
        lines: Receiver<Vec<u8>>,
        overflow: Arc<AtomicBool>,
        stopped: bool,
    }

    fn reader(
        pipe: impl Read + Send + 'static,
        sender: SyncSender<Vec<u8>>,
        overflow: Arc<AtomicBool>,
    ) -> Result<JoinHandle<()>> {
        std::thread::Builder::new()
            .name("profile-login-pipe".into())
            .spawn(move || {
                let mut input = BufReader::new(pipe);
                let mut total: usize = 0;
                loop {
                    let mut line = Vec::new();
                    match input
                        .by_ref()
                        .take((MAX_LINE + 1) as u64)
                        .read_until(b'\n', &mut line)
                    {
                        Ok(0) => return,
                        Ok(count) => {
                            total = total.saturating_add(count);
                            if line.len() > MAX_LINE
                                || total > MAX_STREAM
                                || sender.try_send(line).is_err()
                            {
                                overflow.store(true, Ordering::Release);
                                return;
                            }
                        }
                        Err(_) => {
                            overflow.store(true, Ordering::Release);
                            return;
                        }
                    }
                }
            })
            .map_err(|_| Error::DriverUnavailable)
    }

    impl Process {
        pub(super) fn spawn(command: &mut Command) -> Result<Self> {
            let child = command.spawn().map_err(|_| Error::DriverUnavailable)?;
            let group =
                Pid::from_raw(i32::try_from(child.id()).map_err(|_| Error::DriverUnavailable)?);
            let (sender, lines) = mpsc::sync_channel(LINE_QUEUE);
            let mut process = Self {
                child,
                group,
                readers: Vec::new(),
                lines,
                overflow: Arc::new(AtomicBool::new(false)),
                stopped: false,
            };
            let stdout = process
                .child
                .stdout
                .take()
                .ok_or(Error::DriverUnavailable)?;
            let stderr = process
                .child
                .stderr
                .take()
                .ok_or(Error::DriverUnavailable)?;
            process
                .readers
                .push(reader(stdout, sender.clone(), process.overflow.clone())?);
            process
                .readers
                .push(reader(stderr, sender, process.overflow.clone())?);
            Ok(process)
        }

        fn stop(&mut self) {
            if self.stopped {
                return;
            }
            self.stopped = true;
            self.child.stdin.take();
            let _ = killpg(self.group, Signal::SIGKILL);
            let _ = self.child.wait();
            for reader in self.readers.drain(..) {
                let _ = reader.join();
            }
        }
    }

    impl Drop for Process {
        fn drop(&mut self) {
            self.stop();
        }
    }

    pub(super) fn run(
        mut process: Process,
        shared: Arc<Shared>,
        kind: DriverKind,
        deadline: Instant,
    ) {
        let mut prompt = Prompt {
            kind,
            url: None,
            code: None,
            next_code: false,
        };
        if kind == DriverKind::CodexCli {
            process.child.stdin.take();
        }
        let outcome = loop {
            if shared.cancelled.load(Ordering::Acquire) {
                break ConnectionState::Cancelled;
            }
            if Instant::now() >= deadline {
                break ConnectionState::Expired;
            }
            if process.overflow.load(Ordering::Acquire) {
                break ConnectionState::Failed;
            }
            let lines = process.lines.try_iter().collect::<Vec<_>>();
            let mut invalid = false;
            for line in lines {
                if prompt.push(&line).is_err() {
                    invalid = true;
                    break;
                }
            }
            if invalid {
                break ConnectionState::Failed;
            }
            if prompt.ready() {
                if let Ok(mut view) = shared.view.lock() {
                    if view.state == ConnectionState::Starting {
                        view.state = ConnectionState::Waiting;
                        view.auth_url = prompt.url.clone();
                        view.user_code = prompt.code.clone();
                    }
                } else {
                    break ConnectionState::Failed;
                }
            }
            let submission = match shared.submission.lock() {
                Ok(mut value) => value.take(),
                Err(_) => break ConnectionState::Failed,
            };
            if let Some(submission) = submission {
                let Some(mut input) = process.child.stdin.take() else {
                    break ConnectionState::Failed;
                };
                if input
                    .write_all(submission.expose().as_bytes())
                    .and_then(|_| input.write_all(b"\n"))
                    .and_then(|_| input.flush())
                    .is_err()
                {
                    break ConnectionState::Failed;
                }
            }
            match process.child.try_wait() {
                Ok(Some(status)) => {
                    // Drain readers before deciding: a short-lived CLI can exit before
                    // its final challenge/output lines have reached this worker.
                    process.stop();
                    for line in process.lines.try_iter() {
                        if prompt.push(&line).is_err() {
                            invalid = true;
                        }
                    }
                    break if status.success()
                        && prompt.ready()
                        && !invalid
                        && !process.overflow.load(Ordering::Acquire)
                    {
                        ConnectionState::Completed
                    } else {
                        ConnectionState::Failed
                    };
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(_) => break ConnectionState::Failed,
            }
        };
        process.stop();
        if let Ok(mut value) = shared.submission.lock() {
            value.take();
        }
        if let Ok(mut view) = shared.view.lock() {
            view.state = outcome;
            view.auth_url = None;
            view.user_code = None;
            view.error = if outcome == ConnectionState::Failed {
                Some("driver_unavailable")
            } else {
                None
            };
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::cli_runner::CliRunnerConfig;
    use nix::{sys::signal::kill, unistd::Pid};
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

    const CLAUDE_URL: &str = "https://claude.ai/oauth/authorize?code=true&client_id=9d1c250a-e61b-44d9-88ed-5944d1962f5e&response_type=code&redirect_uri=https%3A%2F%2Fplatform.claude.com%2Foauth%2Fcode%2Fcallback&scope=user%3Aprofile%20user%3Ainference&code_challenge=abcdefghijklmnopqrstuvwx_0123456789-ABCDEabcd&code_challenge_method=S256&state=abcdefghijklmnopqrstuvwx";
    const CODEX_PROMPT: &str = "printf '%s\\n' 'https://auth.openai.com/codex/device' '2. Enter this one-time code (expires in 15 minutes)' 'ABCD-EFGHI'";

    struct Fixture {
        _directory: tempfile::TempDir,
        root: PathBuf,
        helper: PathBuf,
    }

    impl Fixture {
        fn new(body: &str) -> Self {
            let directory = tempfile::tempdir().unwrap();
            let root = directory.path().canonicalize().unwrap();
            for name in ["home", "config", "workspace"] {
                fs::create_dir_all(root.join("data").join(name)).unwrap();
                fs::set_permissions(
                    root.join("data").join(name),
                    fs::Permissions::from_mode(0o700),
                )
                .unwrap();
            }
            let helper = root.join("fixture-helper");
            let script = format!(
                r#"#!/bin/sh
workspace="$6"
driver="$8"
shift 8
if [ "$1" = --version ]; then
  if [ "$driver" = codex ]; then printf '%s\n' 'codex-cli 0.146.0'; else printf '%s\n' '2.1.220 (Claude Code)'; fi
  exit 0
fi
[ -f "$workspace/slow-status" ] && sleep 3
case " $* " in
  *" status "*)
    if [ "$driver" = codex ]; then printf '%s\n' 'Not logged in' >&2; else printf '%s\n' '{{"loggedIn":false,"authMethod":"none"}}'; fi
    exit 1 ;;
esac
printf '%s\n' "$@" > "$workspace/login-args"
{body}
"#
            );
            fs::write(&helper, script).unwrap();
            fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
            Self {
                _directory: directory,
                root,
                helper,
            }
        }

        fn runner(&self, kind: DriverKind) -> CliRunner {
            CliRunner::with_test_helper(CliRunnerConfig {
                helper: self.helper.clone(),
                data_dir: self.root.join("data"),
                home: self.root.join("data/home"),
                config: self.root.join("data/config"),
                workspace: self.root.join("data/workspace"),
                kind,
                claude_subscription_opt_in: true,
                // Version/status launch two fixture subprocesses. Full workspace runs
                // many process tests concurrently; their startup is not the TTL test.
                timeout: Duration::from_secs(20),
            })
            .unwrap()
        }
    }

    fn wait_state(
        manager: &CliConnections,
        org: Uuid,
        user: Uuid,
        profile: Uuid,
        id: Uuid,
        desired: ConnectionState,
    ) -> ConnectionView {
        let start = Instant::now();
        loop {
            let view = manager.view(org, user, profile, id).unwrap();
            if view.state == desired {
                return view;
            }
            assert!(!view.state.terminal(), "unexpected terminal state");
            assert!(
                start.elapsed() < Duration::from_secs(3),
                "connection state timeout"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn stopped(pid: i32) {
        let start = Instant::now();
        loop {
            if kill(Pid::from_raw(pid), None).is_err() {
                return;
            }
            #[cfg(target_os = "linux")]
            if fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
                stat.rsplit_once(") ")
                    .is_some_and(|(_, fields)| fields.starts_with('Z'))
            }) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "fixture descendant remains running"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn only_allowlisted_provider_prompts_are_extracted() {
        let mut prompt = Prompt {
            kind: DriverKind::CodexCli,
            url: None,
            code: None,
            next_code: false,
        };
        for line in [
            "private token sk-never-return",
            "https://evil.invalid/codex/device",
            "\x1b[94mhttps://auth.openai.com/codex/device\x1b[0m",
            "2. Enter this one-time code (expires in 15 minutes)",
            "\x1b[94mABCD-EFGHI\x1b[0m",
        ] {
            prompt.push(line.as_bytes()).unwrap();
        }
        assert!(prompt.ready());
        assert_eq!(prompt.code.as_deref(), Some("ABCD-EFGHI"));
        assert_eq!(
            prompt.url.as_deref(),
            Some("https://auth.openai.com/codex/device")
        );
        assert!(plain_line(b"\x1b]52;secret\x07").is_err());
        assert!(claude_url(CLAUDE_URL));
        for invalid in [
            CLAUDE_URL.replace("https://claude.ai/", "https://claude.ai.evil.invalid/"),
            CLAUDE_URL.replace("platform.claude.com", "evil.invalid"),
            format!("{CLAUDE_URL}&state=duplicate"),
            format!("{CLAUDE_URL}#secret"),
            CLAUDE_URL.replace("S256", "plain"),
        ] {
            assert!(!claude_url(&invalid));
        }
    }

    #[test]
    fn codex_sessions_are_bound_and_cancel_kills_the_process_group() {
        let fixture = Fixture::new(&format!(
            "{CODEX_PROMPT}\nsleep 30 &\nprintf '%s' \"$!\" > \"$workspace/child\"\nwait"
        ));
        let manager = CliConnections::new();
        let (org, user, profile) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let initial = manager
            .start(org, user, profile, fixture.runner(DriverKind::CodexCli))
            .unwrap();
        let view = wait_state(
            &manager,
            org,
            user,
            profile,
            initial.id,
            ConnectionState::Waiting,
        );
        assert_eq!(view.user_code.as_deref(), Some("ABCD-EFGHI"));
        for (o, u, p) in [
            (Uuid::new_v4(), user, profile),
            (org, Uuid::new_v4(), profile),
            (org, user, Uuid::new_v4()),
        ] {
            assert!(matches!(
                manager.view(o, u, p, initial.id),
                Err(Error::NotFound)
            ));
            assert!(matches!(
                manager.cancel(o, u, p, initial.id),
                Err(Error::NotFound)
            ));
        }
        assert!(matches!(
            manager.submit(
                org,
                user,
                profile,
                initial.id,
                &Secret::new("not used".into())
            ),
            Err(Error::Conflict)
        ));
        let cancelled = manager.cancel(org, user, profile, initial.id).unwrap();
        assert!(cancelled.state == ConnectionState::Cancelled);
        assert!(cancelled.auth_url.is_none() && cancelled.user_code.is_none());
        let pid = fs::read_to_string(fixture.root.join("data/workspace/child"))
            .unwrap()
            .parse()
            .unwrap();
        stopped(pid);
        assert!(
            fs::read_to_string(fixture.root.join("data/workspace/login-args"))
                .unwrap()
                .contains("--device-auth")
        );
    }

    #[test]
    fn a_slow_status_check_does_not_block_other_sessions() {
        let fixture = Fixture::new(&format!("{CODEX_PROMPT}\nsleep 30"));
        let manager = CliConnections::new();
        let (org, user, profile) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let first = manager
            .start(org, user, profile, fixture.runner(DriverKind::CodexCli))
            .unwrap();
        wait_state(
            &manager,
            org,
            user,
            profile,
            first.id,
            ConnectionState::Waiting,
        );
        // The fixture's status check now sleeps 3 s, so the second start waits in it.
        fs::write(fixture.root.join("data/workspace/slow-status"), "").unwrap();
        let other = Uuid::new_v4();
        std::thread::scope(|scope| {
            let starting = scope
                .spawn(|| manager.start(org, user, other, fixture.runner(DriverKind::CodexCli)));
            std::thread::sleep(Duration::from_millis(500));
            let started = Instant::now();
            manager.view(org, user, profile, first.id).unwrap();
            assert!(started.elapsed() < Duration::from_secs(2));
            let second = starting.join().unwrap().unwrap();
            manager.cancel(org, user, other, second.id).unwrap();
        });
        manager.cancel(org, user, profile, first.id).unwrap();
    }

    #[test]
    fn a_burst_of_output_lines_does_not_fail_the_login() {
        let fixture = Fixture::new(&format!(
            "i=0\nwhile [ $i -lt 300 ]; do printf '%s\\n' filler; i=$((i+1)); done\n{CODEX_PROMPT}\nsleep 30"
        ));
        let manager = CliConnections::new();
        let (org, user, profile) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let initial = manager
            .start(org, user, profile, fixture.runner(DriverKind::CodexCli))
            .unwrap();
        let view = wait_state(
            &manager,
            org,
            user,
            profile,
            initial.id,
            ConnectionState::Waiting,
        );
        assert_eq!(view.user_code.as_deref(), Some("ABCD-EFGHI"));
        manager.cancel(org, user, profile, initial.id).unwrap();
    }

    #[test]
    fn claude_manual_code_is_one_shot_and_never_returned_or_logged() {
        let fixture = Fixture::new(&format!(
            "printf '%s\\n' '{CLAUDE_URL}'\nIFS= read -r code\n[ \"$code\" = 'authorization-code#state-value-123' ] || exit 7\nprintf '%s\\n' 'private-provider-token-not-returned'\nexit 0"
        ));
        let manager = CliConnections::new();
        let (org, user, profile) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let initial = manager
            .start(org, user, profile, fixture.runner(DriverKind::ClaudeCli))
            .unwrap();
        let waiting = wait_state(
            &manager,
            org,
            user,
            profile,
            initial.id,
            ConnectionState::Waiting,
        );
        assert_eq!(waiting.auth_url.as_deref(), Some(CLAUDE_URL));
        assert!(matches!(
            manager.submit(
                org,
                user,
                profile,
                initial.id,
                &Secret::new("bad\ncode".into())
            ),
            Err(Error::InvalidInput)
        ));
        let secret = Secret::new("authorization-code#state-value-123".into());
        manager
            .submit(org, user, profile, initial.id, &secret)
            .unwrap();
        assert!(matches!(
            manager.submit(org, user, profile, initial.id, &secret),
            Err(Error::Conflict)
        ));
        let complete = wait_state(
            &manager,
            org,
            user,
            profile,
            initial.id,
            ConnectionState::Completed,
        );
        let json = serde_json::to_string(&complete).unwrap();
        assert!(!json.contains(secret.expose()) && !json.contains("private-provider-token"));
        assert!(complete.auth_url.is_none() && complete.user_code.is_none());
    }

    #[test]
    fn bounds_expiry_and_shutdown_release_jobs_without_new_starts() {
        let fixture = Fixture::new(&format!("{CODEX_PROMPT}\nsleep 30"));
        let manager = CliConnections::new();
        let (org, user, profile) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let initial = manager
            .start(org, user, profile, fixture.runner(DriverKind::CodexCli))
            .unwrap();
        assert!(matches!(
            manager.start(org, user, profile, fixture.runner(DriverKind::CodexCli)),
            Err(Error::Conflict)
        ));
        manager
            .start(
                org,
                user,
                Uuid::new_v4(),
                fixture.runner(DriverKind::CodexCli),
            )
            .unwrap();
        assert!(matches!(
            manager.start(
                org,
                user,
                Uuid::new_v4(),
                fixture.runner(DriverKind::CodexCli)
            ),
            Err(Error::Conflict)
        ));
        let start = Instant::now();
        manager.shutdown().unwrap();
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(matches!(
            manager.view(org, user, profile, initial.id),
            Err(Error::NotFound)
        ));
        assert!(matches!(
            manager.start(org, user, profile, fixture.runner(DriverKind::CodexCli)),
            Err(Error::DriverUnavailable)
        ));
        let manager = CliConnections::new();
        let initial = manager
            .start_with_ttl(
                org,
                user,
                profile,
                fixture.runner(DriverKind::CodexCli),
                Duration::from_millis(100),
            )
            .unwrap();
        let expired = wait_state(
            &manager,
            org,
            user,
            profile,
            initial.id,
            ConnectionState::Expired,
        );
        assert!(expired.auth_url.is_none() && expired.user_code.is_none());
    }

    #[test]
    fn failed_or_excessive_output_is_not_success_or_a_transcript() {
        for body in [
            "head -c 70000 /dev/zero",
            "printf '%s\\n' 'sk-private-diagnostic'; exit 19",
            "exit 0",
        ] {
            let fixture = Fixture::new(body);
            let manager = CliConnections::new();
            let (org, user, profile) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
            let initial = manager
                .start(org, user, profile, fixture.runner(DriverKind::CodexCli))
                .unwrap();
            let failed = wait_state(
                &manager,
                org,
                user,
                profile,
                initial.id,
                ConnectionState::Failed,
            );
            assert_eq!(failed.error, Some("driver_unavailable"));
            assert!(failed.auth_url.is_none() && failed.user_code.is_none());
            assert!(
                !serde_json::to_string(&failed)
                    .unwrap()
                    .contains("sk-private")
            );
        }
    }

    #[test]
    fn existing_login_is_preserved_before_device_auth_can_clear_it() {
        let fixture = Fixture::new("exit 99");
        let script = fs::read_to_string(&fixture.helper)
            .unwrap()
            .replace("'Not logged in' >&2", "'Logged in using ChatGPT' >&2")
            .replace("exit 1 ;;", "exit 0 ;;");
        fs::write(&fixture.helper, script).unwrap();
        let manager = CliConnections::new();
        assert!(matches!(
            manager.start(
                Uuid::new_v4(),
                Uuid::new_v4(),
                Uuid::new_v4(),
                fixture.runner(DriverKind::CodexCli)
            ),
            Err(Error::Conflict)
        ));
        assert!(!fixture.root.join("data/workspace/login-args").exists());
    }

    #[test]
    fn antigravity_login_url_validation_accepts_official_hosts_only() {
        assert!(antigravity_url(
            "https://accounts.google.com/o/oauth2/v2/auth?client_id=test"
        ));
        assert!(antigravity_url("https://antigravity.google/auth/cli"));
        assert!(!antigravity_url(
            "http://accounts.google.com/o/oauth2/v2/auth"
        ));
        assert!(!antigravity_url("https://evil.example/o/oauth2/v2/auth"));
        assert!(!antigravity_url(
            "https://user:pass@accounts.google.com/o/oauth2/v2/auth"
        ));
        assert!(!antigravity_url(
            "https://accounts.google.com:8443/o/oauth2/v2/auth"
        ));
        assert!(!antigravity_url(
            "https://accounts.google.com/o/oauth2/v2/auth#fragment"
        ));
    }
}
