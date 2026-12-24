//! Stable ACP v1 client for one fixed, operator-provisioned sandboxed agent binary.
use crate::{AgentDriver, DriverResponse};
use agent_client_protocol::{
    ByteStreams, Client, schema::ProtocolVersion, v1::schema::InitializeRequest,
};
use botbook_core::{Error, OrganizationContext, Result, SessionContext};
use futures::{TryStreamExt, io::AllowStdIo};
use std::{
    fs,
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const MAX_PROMPT_BYTES: usize = 256 * 1024;
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const MAX_STDOUT_BYTES: usize = 4 * 1024 * 1024;
const MAX_STDERR_BYTES: usize = 1024 * 1024;
const AGENT_NAME: &str = "botbook-acp-agent";

#[cfg(unix)]
struct HelperGroup {
    child: std::process::Child,
    pid: nix::unistd::Pid,
    stopped: bool,
}

#[cfg(unix)]
impl HelperGroup {
    fn stop(&mut self) {
        if self.stopped {
            return;
        }
        self.stopped = true;
        use nix::sys::signal::{Signal, killpg};
        // The leader may already have exited while descendants still hold its pipes.
        // Always signal the process group before reaping the leader.
        let _ = killpg(self.pid, Signal::SIGKILL);
        let _ = self.child.kill();
    }
}

#[cfg(unix)]
impl Drop for HelperGroup {
    fn drop(&mut self) {
        self.stop();
        let _ = self.child.wait();
    }
}

#[cfg(unix)]
struct HelperSupervisor {
    group: HelperGroup,
    threads: Vec<thread::JoinHandle<()>>,
}

#[cfg(unix)]
impl HelperSupervisor {
    fn finish_success(&mut self, grace: Duration) -> Result<Option<std::process::ExitStatus>> {
        let deadline = Instant::now() + grace;
        let mut natural_status = None;
        while Instant::now() < deadline {
            if let Some(status) = self
                .group
                .child
                .try_wait()
                .map_err(|_| Error::DriverUnavailable)?
            {
                natural_status = Some(status);
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        // Reap an exited leader and then always remove any remaining group descendants.
        self.group.stop();
        self.group
            .child
            .wait()
            .map_err(|_| Error::DriverUnavailable)?;
        let mut joined = true;
        for handle in self.threads.drain(..) {
            joined &= handle.join().is_ok();
        }
        if joined {
            Ok(natural_status)
        } else {
            Err(Error::DriverUnavailable)
        }
    }

    fn cleanup(&mut self) -> Result<std::process::ExitStatus> {
        self.group.stop();
        let status = self
            .group
            .child
            .wait()
            .map_err(|_| Error::DriverUnavailable)?;
        let mut joined = true;
        for handle in self.threads.drain(..) {
            joined &= handle.join().is_ok();
        }
        if joined {
            Ok(status)
        } else {
            Err(Error::DriverUnavailable)
        }
    }
}

#[cfg(unix)]
impl Drop for HelperSupervisor {
    fn drop(&mut self) {
        self.group.stop();
        let _ = self.group.child.wait();
        for handle in self.threads.drain(..) {
            let _ = handle.join();
        }
    }
}

#[derive(serde::Serialize)]
struct PromptEnvelope<'a> {
    untrusted_session_context: Option<&'a SessionContext>,
    untrusted_organization_context: Option<&'a OrganizationContext>,
    untrusted_user_input: &'a str,
}

/// There is no arbitrary command or argv field. The sandbox accepts only this exact executable
/// identity and the fixed `--stdio` argument; this runner is constructed by the trusted daemon.
pub struct AcpRunner {
    helper: PathBuf,
    data_dir: PathBuf,
    home: PathBuf,
    config: PathBuf,
    workspace: PathBuf,
    timeout: Duration,
    cancellation: Option<Arc<AtomicBool>>,
    profile_lease: Option<crate::runtime::ProfileLease>,
}

impl AcpRunner {
    pub(crate) fn new(
        helper: PathBuf,
        data_dir: PathBuf,
        home: PathBuf,
        config: PathBuf,
        workspace: PathBuf,
        timeout: Duration,
    ) -> Result<Self> {
        if !cfg!(target_os = "linux") || timeout.is_zero() || timeout > Duration::from_secs(600) {
            return Err(Error::DriverUnavailable);
        }
        let runner = Self {
            helper,
            data_dir,
            home,
            config,
            workspace,
            timeout,
            cancellation: None,
            profile_lease: None,
        };
        runner.validate_paths()?;
        Ok(runner)
    }

    pub(crate) fn with_cancellation(mut self, cancellation: Arc<AtomicBool>) -> Self {
        self.cancellation = Some(cancellation);
        self
    }

    pub(crate) fn with_profile_lease(mut self, lease: crate::runtime::ProfileLease) -> Self {
        self.profile_lease = Some(lease);
        self
    }

    #[cfg(all(test, unix))]
    fn with_test_paths(
        helper: PathBuf,
        data_dir: PathBuf,
        home: PathBuf,
        config: PathBuf,
        workspace: PathBuf,
        timeout: Duration,
    ) -> Result<Self> {
        let runner = Self {
            helper,
            data_dir,
            home,
            config,
            workspace,
            timeout,
            cancellation: None,
            profile_lease: None,
        };
        runner.validate_paths()?;
        Ok(runner)
    }

    fn cancelled(&self) -> bool {
        self.cancellation
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
    }

    #[cfg(unix)]
    fn validate_paths(&self) -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let root = fs::canonicalize(&self.data_dir).map_err(|_| Error::DriverUnavailable)?;
        if !self.data_dir.is_absolute() || root != self.data_dir {
            return Err(Error::DriverUnavailable);
        }
        for path in [&self.home, &self.config, &self.workspace] {
            let canonical = fs::canonicalize(path).map_err(|_| Error::DriverUnavailable)?;
            let metadata = fs::metadata(path).map_err(|_| Error::DriverUnavailable)?;
            if !path.is_absolute()
                || canonical != *path
                || !path.starts_with(&root)
                || *path == root
                || !metadata.is_dir()
                || metadata.permissions().mode() & 0o077 != 0
            {
                return Err(Error::DriverUnavailable);
            }
        }
        for (left, right) in [
            (&self.home, &self.config),
            (&self.home, &self.workspace),
            (&self.config, &self.workspace),
        ] {
            if left.starts_with(right) || right.starts_with(left) {
                return Err(Error::DriverUnavailable);
            }
        }
        let helper = fs::canonicalize(&self.helper).map_err(|_| Error::DriverUnavailable)?;
        let metadata = fs::metadata(&helper).map_err(|_| Error::DriverUnavailable)?;
        if !self.helper.is_absolute()
            || helper != self.helper
            || helper.starts_with(&root)
            || !metadata.is_file()
            || metadata.permissions().mode() & 0o022 != 0
            || metadata.permissions().mode() & 0o111 == 0
        {
            return Err(Error::DriverUnavailable);
        }
        let temporary = self.workspace.join("tmp");
        match fs::create_dir(&temporary) {
            Ok(()) => fs::set_permissions(&temporary, fs::Permissions::from_mode(0o700))
                .map_err(|_| Error::DriverUnavailable)?,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(Error::DriverUnavailable),
        }
        let metadata = fs::symlink_metadata(&temporary).map_err(|_| Error::DriverUnavailable)?;
        if metadata.file_type().is_symlink()
            || !metadata.is_dir()
            || metadata.permissions().mode() & 0o077 != 0
        {
            return Err(Error::DriverUnavailable);
        }
        Ok(())
    }

    #[cfg(not(unix))]
    fn validate_paths(&self) -> Result<()> {
        Err(Error::DriverUnavailable)
    }

    fn prompt(
        input: &str,
        context: Option<&SessionContext>,
        organization: Option<&OrganizationContext>,
    ) -> Result<String> {
        if input.trim().is_empty()
            || input.len() > MAX_PROMPT_BYTES
            || context.is_some_and(|value| {
                value.messages.len() > 256
                    || value.summary.len() > MAX_PROMPT_BYTES
                    || value
                        .messages
                        .iter()
                        .map(|message| message.content.len())
                        .sum::<usize>()
                        > MAX_PROMPT_BYTES
            })
        {
            return Err(Error::DriverUnavailable);
        }
        let bytes = serde_json::to_vec(&PromptEnvelope {
            untrusted_session_context: context,
            untrusted_organization_context: organization,
            untrusted_user_input: input,
        })
        .map_err(|_| Error::DriverUnavailable)?;
        if bytes.len() > MAX_PROMPT_BYTES {
            return Err(Error::DriverUnavailable);
        }
        let prompt = String::from_utf8(bytes).map_err(|_| Error::DriverUnavailable)?;
        Ok(
            match organization.and_then(|value| value.proactivity.as_ref()) {
                Some(brief) => format!("{}\n\n{prompt}", brief.text()),
                None => prompt,
            },
        )
    }

    #[cfg(unix)]
    fn execute(&self, prompt: String) -> Result<String> {
        use nix::unistd::Pid;
        use std::os::unix::process::CommandExt;

        self.validate_paths()?;
        if self.cancelled() {
            return Err(Error::DriverUnavailable);
        }
        let deadline = Instant::now() + self.timeout;
        let mut command = Command::new(&self.helper);
        command
            .arg("--home")
            .arg(&self.home)
            .arg("--config")
            .arg(&self.config)
            .arg("--workspace")
            .arg(&self.workspace)
            .arg("--")
            .arg(AGENT_NAME)
            .arg("--stdio")
            .env_clear()
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", &self.config)
            .env("TMPDIR", self.workspace.join("tmp"))
            .env("PATH", "/usr/local/bin:/usr/bin:/bin")
            .env("LANG", "C.UTF-8")
            .env("TERM", "dumb")
            .current_dir(&self.workspace)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        let child = command.spawn().map_err(|_| Error::DriverUnavailable)?;
        let group_id = i32::try_from(child.id()).map_err(|_| Error::DriverUnavailable)?;
        let mut supervisor = HelperSupervisor {
            group: HelperGroup {
                child,
                pid: Pid::from_raw(group_id),
                stopped: false,
            },
            threads: Vec::new(),
        };
        let stdin = supervisor
            .group
            .child
            .stdin
            .take()
            .ok_or(Error::DriverUnavailable)?;
        let stdout = supervisor
            .group
            .child
            .stdout
            .take()
            .ok_or(Error::DriverUnavailable)?;
        let stderr = supervisor
            .group
            .child
            .stderr
            .take()
            .ok_or(Error::DriverUnavailable)?;

        let stderr_overflow = Arc::new(AtomicBool::new(false));
        let stderr_overflow_thread = stderr_overflow.clone();
        let stderr_thread = thread::Builder::new()
            .name("acp-stderr-drain".into())
            .spawn(move || {
                let mut stream = stderr;
                let mut buffer = [0u8; 8192];
                let mut total = 0usize;
                loop {
                    match stream.read(&mut buffer) {
                        Ok(0) => return,
                        Ok(count) => {
                            total = total.saturating_add(count);
                            if total > MAX_STDERR_BYTES {
                                stderr_overflow_thread.store(true, Ordering::Release);
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => return,
                    }
                }
            })
            .map_err(|_| Error::DriverUnavailable)?;
        supervisor.threads.push(stderr_thread);

        let stdout_overflow = Arc::new(AtomicBool::new(false));
        let mut stdout = BoundedReader {
            stream: stdout,
            total: 0,
            overflow: stdout_overflow.clone(),
        };
        // Pipe reads block, so they run on their own thread: a pipe wrapped directly as async
        // I/O never yields, and the client side of the connection is never polled again.
        // The channel holds at most MAX_STDOUT_BYTES.
        let (chunks, incoming) = futures::channel::mpsc::unbounded::<std::io::Result<Vec<u8>>>();
        let stdout_thread = thread::Builder::new()
            .name("acp-stdout-read".into())
            .spawn(move || {
                let mut buffer = [0u8; 8192];
                loop {
                    let chunk = match stdout.read(&mut buffer) {
                        Ok(0) => return,
                        Ok(count) => Ok(buffer[..count].to_vec()),
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(error) => Err(error),
                    };
                    let failed = chunk.is_err();
                    if chunks.unbounded_send(chunk).is_err() || failed {
                        return;
                    }
                }
            })
            .map_err(|_| Error::DriverUnavailable)?;
        supervisor.threads.push(stdout_thread);

        let (sender, receiver) = mpsc::sync_channel(1);
        let workspace = self.workspace.clone();
        let agent_thread = thread::Builder::new()
            .name("acp-v1-client".into())
            .spawn(move || {
                let transport = ByteStreams::new(AllowStdIo::new(stdin), incoming.into_async_read());
                let result = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .map_err(|_| Error::DriverUnavailable)
                    .and_then(|runtime| {
                        runtime
                            .block_on(Client.v1().name("botbook").connect_with(
                                transport,
                                async |connection| {
                                    connection
                                        .send_request(InitializeRequest::new(ProtocolVersion::V1))
                                        .block_task()
                                        .await?;
                                    connection
                                        .build_session(&workspace)
                                        .block_task()
                                        .run_until(
                                            async |agent_client_protocol::v1::SessionSetup {
                                                       mut session,
                                                       ..
                                                   }| {
                                                session.send_prompt(prompt)?;
                                                let response = session.read_to_string().await?;
                                                if response.len() > MAX_RESPONSE_BYTES {
                                                    return Err(
                                                        agent_client_protocol::Error::internal_error(),
                                                    );
                                                }
                                                Ok(response)
                                            },
                                        )
                                        .await
                                },
                            ))
                            .map_err(|_| Error::DriverUnavailable)
                    });
                let response = result
                    .and_then(|response| {
                        if response.trim().is_empty() || response.len() > MAX_RESPONSE_BYTES {
                            Err(Error::DriverUnavailable)
                        } else {
                            Ok(response)
                        }
                    });
                let _ = sender.send(response);
            })
            .map_err(|_| Error::DriverUnavailable)?;
        supervisor.threads.push(agent_thread);

        // The agent has no client-side filesystem/terminal handler or extra capabilities.
        // Its permission requests hit the SDK's default -32601 response; no request is approved.
        let mut result = None;
        loop {
            if self.cancelled()
                || Instant::now() >= deadline
                || stdout_overflow.load(Ordering::Acquire)
                || stderr_overflow.load(Ordering::Acquire)
            {
                break;
            }
            match receiver.recv_timeout(Duration::from_millis(10)) {
                Ok(value) => {
                    result = Some(value);
                    break;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if supervisor
                        .group
                        .child
                        .try_wait()
                        .map_err(|_| Error::DriverUnavailable)?
                        .is_some()
                    {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        if let Some(result) = result {
            let natural_status = supervisor.finish_success(Duration::from_secs(1))?;
            if natural_status.is_some_and(|status| !status.success()) {
                return Err(Error::DriverUnavailable);
            }
            result
        } else {
            let _ = supervisor.cleanup()?;
            Err(Error::DriverUnavailable)
        }
    }

    #[cfg(not(unix))]
    fn execute(&self, _prompt: String) -> Result<String> {
        Err(Error::DriverUnavailable)
    }
}

struct BoundedReader {
    stream: std::process::ChildStdout,
    total: usize,
    overflow: Arc<AtomicBool>,
}

impl Read for BoundedReader {
    fn read(&mut self, output: &mut [u8]) -> std::io::Result<usize> {
        if self.total >= MAX_STDOUT_BYTES {
            self.overflow.store(true, Ordering::Release);
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "ACP output limit exceeded",
            ));
        }
        let available = MAX_STDOUT_BYTES - self.total;
        let length = output.len().min(available);
        let count = self.stream.read(&mut output[..length])?;
        self.total = self.total.saturating_add(count);
        Ok(count)
    }
}

impl AgentDriver for AcpRunner {
    fn name(&self) -> &'static str {
        "acp"
    }

    fn answer_with_context(&self, input: &str, context: Option<&SessionContext>) -> Result<String> {
        self.answer_with_environment(input, context, None)
    }

    fn answer_with_environment(
        &self,
        input: &str,
        context: Option<&SessionContext>,
        organization: Option<&OrganizationContext>,
    ) -> Result<String> {
        self.execute(Self::prompt(input, context, organization)?)
    }

    fn answer_with_usage(
        &self,
        input: &str,
        context: Option<&SessionContext>,
        organization: Option<&OrganizationContext>,
    ) -> Result<DriverResponse> {
        self.answer_with_environment(input, context, organization)
            .map(DriverResponse::unmeasured)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_client_protocol::{
        Agent,
        v1::schema::{
            AgentCapabilities, ContentBlock, ContentChunk, InitializeResponse, NewSessionRequest,
            NewSessionResponse, PromptRequest, PromptResponse, SessionId, SessionNotification,
            SessionUpdate, StopReason, TextContent,
        },
    };

    #[cfg(unix)]
    #[test]
    fn process_group_cleanup_kills_descendant_after_leader_exits_and_closes_pipe() {
        use std::os::unix::process::CommandExt;

        let mut child = Command::new("/bin/sh")
            .args(["-c", "sleep 30 & echo $!; exit 0"])
            .stdout(Stdio::piped())
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = i32::try_from(child.id()).unwrap();
        let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut descendant_line = String::new();
        std::io::BufRead::read_line(&mut stdout, &mut descendant_line).unwrap();
        assert!(descendant_line.trim().parse::<i32>().unwrap() > 0);
        let reader = thread::spawn(move || {
            let mut remaining = Vec::new();
            stdout.read_to_end(&mut remaining).unwrap();
        });
        let mut group = HelperGroup {
            child,
            pid: nix::unistd::Pid::from_raw(pid),
            stopped: false,
        };
        let status = group.child.wait().unwrap();
        assert!(status.success());
        group.stop();
        reader.join().unwrap();
    }

    #[test]
    fn bounded_prompt_serializes_untrusted_context_as_json_data() {
        let prompt = AcpRunner::prompt("hello", None, None).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&prompt).unwrap()["untrusted_user_input"],
            "hello"
        );
        assert!(AcpRunner::prompt("  ", None, None).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn profile_workspace_tmp_is_created_private_and_symlinks_are_rejected() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let data = tempfile::tempdir().unwrap();
        let profile = data.path().join("profile");
        let home = profile.join("home");
        let config = profile.join("config");
        let workspace = profile.join("workspace");
        for path in [&home, &config, &workspace] {
            fs::create_dir_all(path).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let helper_root = tempfile::tempdir().unwrap();
        let helper = helper_root.path().join("sandbox");
        fs::write(&helper, b"trusted test helper").unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o755)).unwrap();
        let runner = AcpRunner::with_test_paths(
            fs::canonicalize(&helper).unwrap(),
            fs::canonicalize(data.path()).unwrap(),
            fs::canonicalize(home).unwrap(),
            fs::canonicalize(config).unwrap(),
            fs::canonicalize(&workspace).unwrap(),
            Duration::from_secs(1),
        )
        .unwrap();
        let temporary = workspace.join("tmp");
        let metadata = fs::symlink_metadata(&temporary).unwrap();
        assert!(metadata.is_dir());
        assert_eq!(metadata.permissions().mode() & 0o777, 0o700);
        drop(runner);
        fs::remove_dir(&temporary).unwrap();
        let outside = data.path().join("outside");
        fs::create_dir(&outside).unwrap();
        symlink(outside, &temporary).unwrap();
        assert!(
            AcpRunner::with_test_paths(
                fs::canonicalize(helper_root.path().join("sandbox")).unwrap(),
                fs::canonicalize(data.path()).unwrap(),
                fs::canonicalize(data.path().join("profile/home")).unwrap(),
                fs::canonicalize(data.path().join("profile/config")).unwrap(),
                fs::canonicalize(workspace).unwrap(),
                Duration::from_secs(1),
            )
            .is_err()
        );
    }

    /// A scripted agent on real child pipes: each request is answered only after it arrives.
    #[cfg(unix)]
    fn scripted_runner(script: &str) -> (AcpRunner, tempfile::TempDir, tempfile::TempDir) {
        use std::os::unix::fs::PermissionsExt;
        let data = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(data.path()).unwrap();
        for name in ["home", "config", "workspace"] {
            fs::create_dir(root.join(name)).unwrap();
            fs::set_permissions(root.join(name), fs::Permissions::from_mode(0o700)).unwrap();
        }
        let helper_root = tempfile::tempdir().unwrap();
        let helper = fs::canonicalize(helper_root.path())
            .unwrap()
            .join("sandbox");
        fs::write(&helper, script).unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o755)).unwrap();
        let runner = AcpRunner::with_test_paths(
            helper,
            root.clone(),
            root.join("home"),
            root.join("config"),
            root.join("workspace"),
            Duration::from_secs(10),
        )
        .unwrap();
        (runner, data, helper_root)
    }

    #[cfg(unix)]
    #[test]
    fn a_scripted_child_agent_answers_over_real_pipes() {
        let (runner, _data, _helper) = scripted_runner(
            r#"#!/bin/sh
while IFS= read -r line; do
  id=$(printf '%s\n' "$line" | sed -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{}}}\n' "$id" ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"fixture"}}\n' "$id" ;;
    *'"method":"session/prompt"'*)
      printf '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"fixture","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"pipe answer"}}}}\n'
      printf '{"jsonrpc":"2.0","id":%s,"result":{"stopReason":"end_turn"}}\n' "$id" ;;
  esac
done
"#,
        );
        assert_eq!(
            runner.answer_with_context("hello", None).unwrap(),
            "pipe answer"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_silent_or_departed_child_agent_ends_the_run() {
        for script in [
            "#!/bin/sh\nexec sleep 30\n",
            "#!/bin/sh\nread line\nexit 0\n",
        ] {
            let (mut runner, _data, _helper) = scripted_runner(script);
            runner.timeout = Duration::from_secs(1);
            let started = Instant::now();
            assert!(runner.answer_with_context("hello", None).is_err());
            assert!(started.elapsed() < Duration::from_secs(8));
        }
    }

    #[test]
    fn sdk_v1_fixture_runs_initialize_new_session_and_prompt_without_model_or_network() {
        let agent = Agent
            .v1()
            .name("fixture")
            .on_receive_request(
                async |request: InitializeRequest, responder, _connection| {
                    responder.respond(
                        InitializeResponse::new(request.protocol_version)
                            .agent_capabilities(AgentCapabilities::new()),
                    )
                },
                agent_client_protocol::on_receive_request!(),
            )
            .on_receive_request(
                async |_request: NewSessionRequest, responder, _connection| {
                    responder.respond(NewSessionResponse::new(SessionId::new("fixture-session")))
                },
                agent_client_protocol::on_receive_request!(),
            )
            .on_receive_request(
                async |request: PromptRequest, responder, connection| {
                    connection.send_notification(SessionNotification::new(
                        request.session_id,
                        SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::Text(
                            TextContent::new("fixture answer"),
                        ))),
                    ))?;
                    responder.respond(PromptResponse::new(StopReason::EndTurn))
                },
                agent_client_protocol::on_receive_request!(),
            );
        let result = futures::executor::block_on(Client.v1().name("botbook-test").connect_with(
            agent,
            async |connection| {
                connection
                    .send_request(InitializeRequest::new(ProtocolVersion::V1))
                    .block_task()
                    .await?;
                connection
                    .build_session("/tmp")
                    .block_task()
                    .run_until(
                        async |agent_client_protocol::v1::SessionSetup { mut session, .. }| {
                            session.send_prompt("fixture prompt")?;
                            session.read_to_string().await
                        },
                    )
                    .await
            },
        ));
        assert_eq!(result.unwrap(), "fixture answer");
    }

    #[cfg(unix)]
    #[test]
    fn successful_cleanup_preserves_leader_status_and_kills_descendants() {
        use std::os::unix::process::CommandExt;

        fn assert_group_stopped(group: i32) {
            let start = Instant::now();
            loop {
                #[cfg(target_os = "linux")]
                let has_running_member = {
                    let processes = fs::read_dir("/proc").unwrap();
                    processes.flatten().any(|entry| {
                        let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
                            return false;
                        };
                        let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
                            return false;
                        };
                        let Some((_, fields)) = stat.rsplit_once(") ") else {
                            return false;
                        };
                        let mut fields = fields.split_whitespace();
                        let Some(state) = fields.next() else {
                            return false;
                        };
                        let _parent = fields.next();
                        let Some(process_group) =
                            fields.next().and_then(|value| value.parse::<i32>().ok())
                        else {
                            return false;
                        };
                        process_group == group && !matches!(state, "Z" | "X")
                    })
                };
                #[cfg(not(target_os = "linux"))]
                let has_running_member =
                    nix::sys::signal::killpg(nix::unistd::Pid::from_raw(group), None).is_ok();

                if !has_running_member {
                    return;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(2),
                    "fixture process group still has a live member"
                );
                thread::sleep(Duration::from_millis(10));
            }
        }

        let mut child = Command::new("/bin/sh")
            .args(["-c", "sleep 30 & echo $!; exit 0"])
            .stdout(Stdio::piped())
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = i32::try_from(child.id()).unwrap();
        let stdout = child.stdout.take().unwrap();
        let mut stdout = std::io::BufReader::new(stdout);
        let mut descendant_pid = String::new();
        std::io::BufRead::read_line(&mut stdout, &mut descendant_pid).unwrap();
        let descendant_pid = descendant_pid.trim().parse::<i32>().unwrap();
        assert!(
            nix::sys::signal::kill(nix::unistd::Pid::from_raw(descendant_pid), None).is_ok(),
            "fixture descendant must be alive before cleanup"
        );
        let stdout = stdout.into_inner();
        let reader = thread::spawn(move || {
            let mut stream = stdout;
            let mut remaining = Vec::new();
            stream.read_to_end(&mut remaining).unwrap();
        });
        let mut supervisor = HelperSupervisor {
            group: HelperGroup {
                child,
                pid: nix::unistd::Pid::from_raw(pid),
                stopped: false,
            },
            threads: vec![reader],
        };
        let natural_status = supervisor
            .finish_success(Duration::from_secs(1))
            .unwrap()
            .unwrap();
        assert!(natural_status.success());
        assert_group_stopped(pid);
    }
}
