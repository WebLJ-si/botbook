//! One long-running sandbox pod per connected CLI profile, so a task does not wait for a pod.
//!
//! The pod runs job scripts which the server drops into the profile's `.jobs` directory, and
//! reports each exit code next to them. Neither CLI gets a tool which can write files
//! (`--tools ""`, Codex read-only without a shell), so a model cannot queue jobs itself.
//! A task falls back to its own one-shot pod whenever the warm pod does not take the job.

use super::{delete_pod, is_available, pod_phase_and_reason, spawn_pod};
use botbook_core::log::{Level, emit};
use botbook_core::{Error, Result, Uuid};
use serde_json::json;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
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

fn server_beat(workspace: &Path) {
    let dir = workspace.join(JOBS_DIR);
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(dir.join(SERVER_HEARTBEAT), "");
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
        let dir = workspace.join(JOBS_DIR);
        let staged = dir.join(format!("{id}.new"));
        let queued = dir.join(format!("{id}.job"));
        fs::write(&staged, script).ok()?;
        fs::rename(&staged, &queued).ok()?;
        let deadline = Instant::now() + pickup;
        while queued.exists() {
            if Instant::now() >= deadline {
                // Removing wins only if the runner has not renamed it; then nothing ran.
                if fs::remove_file(&queued).is_ok() {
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

    fn path(&self, extension: &str) -> PathBuf {
        self.workspace
            .join(JOBS_DIR)
            .join(format!("{}.{extension}", self.id))
    }

    fn exit_code(&self) -> Option<i32> {
        fs::read_to_string(self.path("exit"))
            .ok()?
            .trim()
            .parse()
            .ok()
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
        if self.exit_code().is_none() {
            delete_pod(&self.pod);
            let _ = fs::remove_file(self.workspace.join(JOBS_DIR).join(HEARTBEAT));
        }
        for extension in ["job", "run", "tmp", "exit"] {
            let _ = fs::remove_file(self.path(extension));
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
    static SEEN: OnceLock<Mutex<HashSet<Uuid>>> = OnceLock::new();
    let first = SEEN
        .get_or_init(Default::default)
        .lock()
        .is_ok_and(|mut seen| seen.insert(profile));
    let name = pod_name(profile);
    if first {
        // A pod left from before this start may run an older image.
        delete_pod(&name);
        let _ = fs::remove_file(workspace.join(JOBS_DIR).join(HEARTBEAT));
    } else if alive(workspace) {
        return;
    }
    match pod_phase_and_reason(&name).0.as_deref() {
        None => {
            let started = spawn_pod(&name, org, profile, &runner_script(), Vec::new(), "Never");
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

/// Keeps one sandbox online for every connected profile, until the process ends.
pub fn keep_warm(data_dir: PathBuf) -> Result<()> {
    if !enabled() || !is_available() {
        return Ok(());
    }
    std::thread::Builder::new()
        .name("cli-warm-pods".to_owned())
        .spawn(move || {
            loop {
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

/// Removes the warm pods on shutdown, so stopping the app does not wait for them to expire.
pub fn stop_warm(data_dir: &Path) {
    STOPPING.store(true, Ordering::Release);
    if !is_available() {
        return;
    }
    for (_, profile, _) in connected_profiles(data_dir) {
        delete_pod(&pod_name(profile));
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
            assert!(!job.path("exit").exists());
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
