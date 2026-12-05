//! One long-running sandbox pod per connected CLI profile, so a task does not wait for a pod.
//!
//! The pod runs job scripts which the server drops into the profile's `.jobs` directory, and
//! reports each exit code next to them. Neither CLI gets a tool which can write files
//! (`--tools ""`, Codex read-only without a shell), so a model cannot queue jobs itself.
//! A task falls back to its own one-shot pod whenever the warm pod does not take the job.

use super::profile_fs::Folder;
use super::{delete_pod, delete_sandbox_pods, is_available, pod_phase_and_reason, spawn_pod};
use botbook_core::log::{Level, emit};
use botbook_core::{Error, Result, Uuid};
use serde_json::json;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const JOBS_DIR: &str = ".jobs";
const HEARTBEAT: &str = "alive";
/// Touched by the server. A runner left without a server ends itself: the pod has no owner which
/// the host could scale down, and a running pod can keep TrueNAS waiting to stop the app.
const SERVER_HEARTBEAT: &str = "server";
static STOPPING: AtomicBool = AtomicBool::new(false);
/// The runner beats several times a second; this tolerates a busy host and shared storage.
const STALE: Duration = Duration::from_secs(10);
const PICKUP: Duration = Duration::from_secs(5);
const CHECK_EVERY: Duration = Duration::from_secs(30);

pub fn enabled() -> bool {
    !std::env::var("BOTBOOK_CLI_WARM_PODS")
        .is_ok_and(|value| matches!(value.trim(), "0" | "false" | "no"))
}

fn pod_name(profile: Uuid) -> String {
    format!("botbook-warm-{}", profile.simple())
}

/// Jobs run in the background so the heartbeat continues and tasks may overlap.
pub(super) fn runner_script() -> String {
    format!(
        "mkdir -p /profile/home /profile/config /profile/workspace/.tmp /profile/workspace/.cache /profile/workspace/{JOBS_DIR} && cd /profile/workspace; \
         rm -f {JOBS_DIR}/*.job; \
         beat=0; while :; do \
           if [ $((beat % 50)) -eq 0 ] && [ -z \"$(find {JOBS_DIR}/{SERVER_HEARTBEAT} -mmin -2 2>/dev/null)\" ]; then exit 0; fi; \
           beat=$((beat+1)); \
           touch {JOBS_DIR}/{HEARTBEAT}; \
           for job in {JOBS_DIR}/*.job; do \
             [ -f \"$job\" ] || continue; \
             name=\"${{job%.job}}\"; \
             mv \"$job\" \"$name.run\" 2>/dev/null || continue; \
             ( sh \"$name.run\"; echo $? > \"$name.tmp\"; mv \"$name.tmp\" \"$name.exit\"; rm -f \"$name.run\" ) & \
           done; \
           sleep 0.2; \
         done"
    )
}

/// The jobs folder, reached without following anything the pod may have put in the way.
fn jobs(workspace: &Path) -> io::Result<Folder> {
    Folder::open(workspace)?.child(JOBS_DIR)
}

fn server_beat(workspace: &Path) {
    let _ = fs::create_dir_all(workspace);
    if let Ok(jobs) = jobs(workspace) {
        let _ = jobs.write(SERVER_HEARTBEAT, b"");
    }
}

fn alive(workspace: &Path) -> bool {
    fs::metadata(workspace.join(JOBS_DIR).join(HEARTBEAT))
        .and_then(|meta| meta.modified())
        // A timestamp slightly ahead of this clock is still fresh.
        .is_ok_and(|at| at.elapsed().map_or(true, |age| age < STALE))
}

/// A task running inside the warm pod.
pub(super) struct Job {
    workspace: PathBuf,
    id: String,
    pod: String,
}

impl Job {
    /// `None` means the warm pod is not taking work; the caller starts a one-shot pod.
    pub(super) fn submit(profile: Uuid, workspace: &Path, id: &str, script: &str) -> Option<Self> {
        Self::submit_within(profile, workspace, id, script, PICKUP)
    }

    fn submit_within(
        profile: Uuid,
        workspace: &Path,
        id: &str,
        script: &str,
        pickup: Duration,
    ) -> Option<Self> {
        if !enabled() || !alive(workspace) {
            return None;
        }
        let folder = jobs(workspace).ok()?;
        let (staged, name) = (format!("{id}.new"), format!("{id}.job"));
        folder.write(&staged, script.as_bytes()).ok()?;
        folder.rename(&staged, &name).ok()?;
        let queued = workspace.join(JOBS_DIR).join(&name);
        let deadline = Instant::now() + pickup;
        while queued.exists() {
            if Instant::now() >= deadline {
                // Removing wins only if the runner has not renamed it; then nothing ran.
                if folder.remove(&name).is_ok() {
                    return None;
                }
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Some(Self {
            workspace: workspace.to_path_buf(),
            id: id.to_owned(),
            pod: pod_name(profile),
        })
    }

    fn file_name(&self, extension: &str) -> String {
        format!("{}.{extension}", self.id)
    }

    fn exit_code(&self) -> Option<i32> {
        let mut text = String::new();
        jobs(&self.workspace)
            .ok()?
            .reader(self.file_name("exit"))
            .ok()?
            .take(16)
            .read_to_string(&mut text)
            .ok()?;
        text.trim().parse().ok()
    }

    /// The same vocabulary as a one-shot pod's phase and reason.
    pub(super) fn phase(&self) -> (Option<String>, Option<String>) {
        let (phase, reason) = match self.exit_code() {
            Some(0) => ("Succeeded", None),
            Some(code) => ("Failed", Some(format!("exit {code}"))),
            None if alive(&self.workspace) => ("Running", None),
            None => ("Failed", Some("warm sandbox stopped".to_owned())),
        };
        (Some(phase.to_owned()), reason)
    }

    /// An unfinished job is stopped with its pod, which `keep_warm` then replaces.
    pub(super) fn finish(&self) {
        let unfinished = self.exit_code().is_none();
        if unfinished {
            delete_pod(&self.pod);
        }
        let Ok(folder) = jobs(&self.workspace) else {
            return;
        };
        if unfinished {
            let _ = folder.remove(HEARTBEAT);
        }
        for extension in ["job", "run", "tmp", "exit"] {
            let _ = folder.remove(self.file_name(extension));
        }
    }
}

/// Profiles under `data_dir` which hold a Claude or Codex sign-in.
fn connected_profiles(data_dir: &Path) -> Vec<(Uuid, Uuid, PathBuf)> {
    let entries = |path: PathBuf| {
        fs::read_dir(path)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let id = Uuid::parse_str(entry.file_name().to_str()?).ok()?;
                Some((id, entry.path()))
            })
    };
    entries(data_dir.join("organizations"))
        .flat_map(|(org, path)| {
            entries(path.join("profiles")).map(move |(profile, path)| (org, profile, path))
        })
        .filter(|(_, _, path)| {
            [".claude_token", ".credentials.json", "auth.json"]
                .iter()
                .any(|name| path.join("config").join(name).is_file())
        })
        .map(|(org, profile, path)| (org, profile, path.join("workspace")))
        .collect()
}

fn check(org: Uuid, profile: Uuid, workspace: &Path) {
    server_beat(workspace);
    let name = pod_name(profile);
    if alive(workspace) {
        return;
    }
    match pod_phase_and_reason(&name).0.as_deref() {
        None => {
            let started = spawn_pod(&name, org, profile, &runner_script(), Vec::new(), None);
            emit(
                if started.is_ok() {
                    Level::Info
                } else {
                    Level::Warn
                },
                "cli_warm_pod_start",
                json!({ "profile_id": profile, "started": started.is_ok() }),
            );
        }
        Some("Failed" | "Succeeded") => delete_pod(&name),
        // Still starting.
        Some(_) => {}
    }
}

/// Clears pods left by an earlier run, then keeps one sandbox online for every connected profile
/// until the process ends.
pub fn keep_warm(data_dir: PathBuf) -> Result<()> {
    if !is_available() {
        return Ok(());
    }
    std::thread::Builder::new()
        .name("cli-warm-pods".to_owned())
        .spawn(move || {
            delete_sandbox_pods();
            while enabled() {
                for (org, profile, workspace) in connected_profiles(&data_dir) {
                    if STOPPING.load(Ordering::Acquire) {
                        return;
                    }
                    check(org, profile, &workspace);
                }
                std::thread::sleep(CHECK_EVERY);
            }
        })
        .map(|_| ())
        .map_err(|_| Error::DriverUnavailable)
}

/// True once shutdown has begun.
pub(super) fn stopping() -> bool {
    STOPPING.load(Ordering::Acquire)
}

/// Removes every sandbox on shutdown, so stopping the app does not wait for them to end.
pub fn stop_sandboxes() {
    STOPPING.store(true, Ordering::Release);
    if is_available() {
        delete_sandbox_pods();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    struct Runner(std::process::Child);
    impl Drop for Runner {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn wait_for(what: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !what() {
            assert!(Instant::now() < deadline, "timed out");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn the_runner_executes_jobs_and_reports_their_exit_code() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_str().unwrap();
        let workspace = dir.path().join("workspace");
        let profile = Uuid::new_v4();
        assert!(Job::submit(profile, &workspace, "early", "true").is_none());
        server_beat(&workspace);
        let _runner = Runner(
            std::process::Command::new("sh")
                .arg("-c")
                .arg(runner_script().replace("/profile", root))
                .spawn()
                .unwrap(),
        );
        wait_for(|| alive(&workspace));
        for (id, script, phase) in [
            ("ok", "echo answer > out.txt", "Succeeded"),
            ("bad", "exit 3", "Failed"),
        ] {
            let job = Job::submit(profile, &workspace, id, script).unwrap();
            wait_for(|| job.exit_code().is_some());
            assert_eq!(job.phase().0.as_deref(), Some(phase));
            job.finish();
            assert!(
                !workspace
                    .join(JOBS_DIR)
                    .join(job.file_name("exit"))
                    .exists()
            );
        }
        assert_eq!(
            fs::read_to_string(workspace.join("out.txt")).unwrap(),
            "answer\n"
        );
    }

    #[test]
    fn a_runner_without_a_server_ends_itself() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_str().unwrap();
        let workspace = dir.path().join("workspace");
        server_beat(&workspace);
        fs::File::options()
            .write(true)
            .open(workspace.join(JOBS_DIR).join(SERVER_HEARTBEAT))
            .unwrap()
            .set_modified(std::time::SystemTime::now() - Duration::from_secs(600))
            .unwrap();
        let mut runner = Runner(
            std::process::Command::new("sh")
                .arg("-c")
                .arg(runner_script().replace("/profile", root))
                .spawn()
                .unwrap(),
        );
        let deadline = Instant::now() + Duration::from_secs(20);
        let status = loop {
            if let Some(status) = runner.0.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < deadline, "runner did not stop");
            std::thread::sleep(Duration::from_millis(50));
        };
        assert!(status.success());
    }

    #[test]
    fn a_job_nobody_takes_is_withdrawn_so_it_cannot_run_twice() {
        let dir = tempfile::tempdir().unwrap();
        let jobs = dir.path().join(JOBS_DIR);
        fs::create_dir_all(&jobs).unwrap();
        fs::write(jobs.join(HEARTBEAT), "").unwrap();
        let taken = Job::submit_within(
            Uuid::new_v4(),
            dir.path(),
            "a",
            "true",
            Duration::from_millis(200),
        );
        assert!(taken.is_none());
        assert!(!jobs.join("a.job").exists());
    }

    #[test]
    fn planted_links_cannot_redirect_the_heartbeat_or_a_job() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        fs::write(&outside, "keep").unwrap();
        let workspace = dir.path().join("workspace");
        server_beat(&workspace);
        let folder = workspace.join(JOBS_DIR);
        fs::remove_file(folder.join(SERVER_HEARTBEAT)).unwrap();
        symlink(&outside, folder.join(SERVER_HEARTBEAT)).unwrap();
        symlink(&outside, folder.join("a.new")).unwrap();
        server_beat(&workspace);
        fs::write(folder.join(HEARTBEAT), "").unwrap();
        assert!(Job::submit(Uuid::new_v4(), &workspace, "a", "true").is_none());
        assert_eq!(fs::read_to_string(&outside).unwrap(), "keep");
        let (redirected, target) = (dir.path().join("redirected"), dir.path().join("target"));
        fs::create_dir_all(&redirected).unwrap();
        fs::create_dir_all(&target).unwrap();
        symlink(&target, redirected.join(JOBS_DIR)).unwrap();
        server_beat(&redirected);
        assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    }

    #[test]
    fn only_signed_in_profiles_are_kept_warm() {
        let dir = tempfile::tempdir().unwrap();
        let (org, signed, other) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let profiles = dir
            .path()
            .join("organizations")
            .join(org.to_string())
            .join("profiles");
        for profile in [signed, other] {
            fs::create_dir_all(profiles.join(profile.to_string()).join("config")).unwrap();
        }
        fs::write(
            profiles.join(signed.to_string()).join("config/auth.json"),
            "{}",
        )
        .unwrap();
        let found = connected_profiles(dir.path());
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].0, found[0].1), (org, signed));
    }
}
