//! Shared, explicitly configured CLI runtime. Kernel capability is observed once before serving.
use crate::cli_runner::{CliRunner, CliRunnerConfig};
use botbook_core::Uuid;
use botbook_core::{DriverKind, Error, Profile, Result};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::{collections::HashSet, sync::Mutex};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub(crate) struct ProfileLease {
    profile: Uuid,
    active: Arc<Mutex<HashSet<Uuid>>>,
}
impl Drop for ProfileLease {
    fn drop(&mut self) {
        if let Ok(mut active) = self.active.lock() {
            active.remove(&self.profile);
        }
    }
}

#[derive(Clone)]
pub struct CliRuntime {
    helper: PathBuf,
    timeout: Duration,
    sandbox_available: bool,
    acp_available: bool,
    cancellation: Arc<AtomicBool>,
    active: Arc<Mutex<HashSet<Uuid>>>,
}

impl CliRuntime {
    pub fn disabled() -> Self {
        Self {
            helper: PathBuf::from("/usr/local/bin/botbook-sandbox"),
            timeout: Duration::from_secs(120),
            sandbox_available: false,
            acp_available: false,
            cancellation: Arc::new(AtomicBool::new(false)),
            active: Arc::new(Mutex::new(HashSet::new())),
        }
    }
    pub fn from_env() -> Result<Self> {
        let helper = std::env::var_os("BOTBOOK_SANDBOX_HELPER")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/usr/local/bin/botbook-sandbox"));
        let timeout = match std::env::var("CLI_TIMEOUT_SECONDS") {
            Ok(raw) => raw.parse::<u64>().map_err(|_| Error::InvalidInput)?,
            Err(std::env::VarError::NotPresent) => 120,
            Err(_) => return Err(Error::InvalidInput),
        };
        if !(1..=600).contains(&timeout) || !helper.is_absolute() {
            return Err(Error::InvalidInput);
        }
        let sandbox_available = probe(&helper);
        let acp_available = sandbox_available && probe_acp(&helper);
        Ok(Self {
            helper,
            timeout: Duration::from_secs(timeout),
            sandbox_available,
            acp_available,
            cancellation: Arc::new(AtomicBool::new(false)),
            active: Arc::new(Mutex::new(HashSet::new())),
        })
    }
    pub fn sandbox_available(&self) -> bool {
        self.sandbox_available
    }
    pub fn acp_available(&self) -> bool {
        self.acp_available
    }
    pub fn shutdown(&self) {
        self.cancellation.store(true, Ordering::Release);
    }
    fn acquire(&self, profile: Uuid) -> Result<ProfileLease> {
        if self.cancellation.load(Ordering::Acquire) {
            return Err(Error::ServiceStopping);
        }
        let mut active = self.active.lock().map_err(|_| Error::Storage)?;
        if !active.insert(profile) {
            return Err(Error::ProfileBusy);
        }
        Ok(ProfileLease {
            profile,
            active: self.active.clone(),
        })
    }
    pub fn runner(
        &self,
        root: &Path,
        profile: &Profile,
        home: PathBuf,
        config: PathBuf,
        workspace: PathBuf,
    ) -> Result<CliRunner> {
        if !self.sandbox_available {
            return Err(Error::SandboxUnavailable);
        }
        if profile.kind == DriverKind::ClaudeCli && !profile.subscription_opt_in {
            return Err(Error::SubscriptionRequired);
        }
        let lease = self.acquire(profile.id)?;
        Ok(
            CliRunner::new(self.config(root, profile, home, config, workspace))?
                .with_cancellation(self.cancellation.clone())
                .with_profile_lease(lease),
        )
    }
    pub fn acp_runner(
        &self,
        root: &Path,
        profile: &Profile,
        home: PathBuf,
        config: PathBuf,
        workspace: PathBuf,
    ) -> Result<crate::acp::AcpRunner> {
        if profile.kind != DriverKind::Acp || !self.acp_available {
            return Err(Error::DriverUnavailable);
        }
        let lease = self.acquire(profile.id)?;
        Ok(crate::acp::AcpRunner::new(
            self.helper.clone(),
            root.to_path_buf(),
            home,
            config,
            workspace,
            self.timeout,
        )?
        .with_cancellation(self.cancellation.clone())
        .with_profile_lease(lease))
    }
    pub fn config(
        &self,
        root: &Path,
        profile: &Profile,
        home: PathBuf,
        config: PathBuf,
        workspace: PathBuf,
    ) -> CliRunnerConfig {
        CliRunnerConfig {
            helper: self.helper.clone(),
            data_dir: root.to_path_buf(),
            home,
            config,
            workspace,
            kind: profile.kind,
            claude_subscription_opt_in: profile.subscription_opt_in,
            timeout: self.timeout,
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn probe(_: &Path) -> bool {
    false
}
#[cfg(not(target_os = "linux"))]
fn probe_acp(_: &Path) -> bool {
    false
}

#[cfg(target_os = "linux")]
fn probe(helper: &Path) -> bool {
    use nix::{
        sys::signal::{Signal, killpg},
        unistd::Pid,
    };
    use std::{
        fs,
        io::Read,
        os::unix::{fs::PermissionsExt, process::CommandExt},
    };
    use std::{
        process::{Command, Stdio},
        time::Instant,
    };
    let Ok(metadata) = fs::symlink_metadata(helper) else {
        return false;
    };
    if !metadata.is_file() || metadata.permissions().mode() & 0o022 != 0 {
        return false;
    }
    let Ok(mut child) = Command::new(helper)
        .arg("--probe")
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
    else {
        return false;
    };
    let Ok(id) = i32::try_from(child.id()) else {
        let _ = child.kill();
        let _ = child.wait();
        return false;
    };
    let output = child.stdout.take().map(|stdout| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            stdout.take(4097).read_to_end(&mut bytes).map(|_| bytes)
        })
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    let success = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => break false,
        }
    };
    // The probe is fixed trusted code, but still do not detach its child or inherited output pipe.
    let _ = killpg(Pid::from_raw(id), Signal::SIGKILL);
    let _ = child.wait();
    let Some(output) = output else {
        return false;
    };
    let Ok(Ok(bytes)) = output.join() else {
        return false;
    };
    if !success || bytes.len() > 4096 {
        return false;
    }
    serde_json::from_slice::<serde_json::Value>(&bytes)
        .ok()
        .is_some_and(|value| {
            value.get("available").and_then(serde_json::Value::as_bool) == Some(true)
        })
}

#[cfg(target_os = "linux")]
fn probe_acp(helper: &Path) -> bool {
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        process::{Command, Stdio},
    };
    let Ok(metadata) = fs::symlink_metadata(helper) else {
        return false;
    };
    if !metadata.is_file() || metadata.permissions().mode() & 0o022 != 0 {
        return false;
    }
    Command::new(helper)
        .arg("--probe-acp")
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success() && output.stdout.len() <= 4096)
        .and_then(|output| serde_json::from_slice::<serde_json::Value>(&output.stdout).ok())
        .is_some_and(|value| value["available"].as_bool() == Some(true))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_lease_prevents_login_model_overlap_and_releases_on_drop() {
        let runtime = CliRuntime::disabled();
        let profile = Uuid::new_v4();
        let lease = runtime.acquire(profile).unwrap();
        assert!(matches!(
            runtime.clone().acquire(profile),
            Err(Error::ProfileBusy)
        ));
        assert!(runtime.acquire(Uuid::new_v4()).is_ok());
        drop(lease);
        assert!(runtime.acquire(profile).is_ok());
        runtime.shutdown();
        assert!(matches!(
            runtime.acquire(profile),
            Err(Error::ServiceStopping)
        ));
    }
}
