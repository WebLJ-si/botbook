//! Fail-closed helper policy. The helper process must remain single-threaded until exec.
use std::{
    ffi::OsString,
    fs,
    path::{Component, Path, PathBuf},
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SandboxError {
    #[error("invalid_input")]
    InvalidInput,
    #[error("sandbox_unavailable")]
    Unavailable,
    #[error("sandbox_setup_failed")]
    Setup,
    #[error("sandbox_probe_failed")]
    Probe,
    #[error("driver_unavailable")]
    Driver,
}
pub type Result<T> = std::result::Result<T, SandboxError>;

#[derive(Clone, Debug)]
pub struct ProfilePaths {
    pub home: PathBuf,
    pub config: PathBuf,
    pub workspace: PathBuf,
    pub data_root: PathBuf,
}

fn uuid_component(value: &std::ffi::OsStr) -> bool {
    let Some(value) = value.to_str() else {
        return false;
    };
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if [8, 13, 18, 23].contains(&index) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

fn directory(path: &Path) -> Result<()> {
    if !path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, Component::RootDir | Component::Normal(_)))
    {
        return Err(SandboxError::InvalidInput);
    }
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component.as_os_str());
        let metadata = fs::symlink_metadata(&current).map_err(|_| SandboxError::InvalidInput)?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(SandboxError::InvalidInput);
        }
    }
    if fs::canonicalize(path)
        .map_err(|_| SandboxError::InvalidInput)?
        .as_os_str()
        != path.as_os_str()
    {
        return Err(SandboxError::InvalidInput);
    }
    Ok(())
}

impl ProfilePaths {
    pub fn validate(home: PathBuf, config: PathBuf, workspace: PathBuf) -> Result<Self> {
        for path in [&home, &config, &workspace] {
            directory(path)?;
        }
        let base = home.parent().ok_or(SandboxError::InvalidInput)?;
        if home.file_name() != Some(std::ffi::OsStr::new("home"))
            || config.file_name() != Some(std::ffi::OsStr::new("config"))
            || workspace.file_name() != Some(std::ffi::OsStr::new("workspace"))
            || config.parent() != Some(base)
            || workspace.parent() != Some(base)
            || !base.file_name().is_some_and(uuid_component)
        {
            return Err(SandboxError::InvalidInput);
        }
        let profiles = base.parent().ok_or(SandboxError::InvalidInput)?;
        let organization = profiles.parent().ok_or(SandboxError::InvalidInput)?;
        let organizations = organization.parent().ok_or(SandboxError::InvalidInput)?;
        let data_root = organizations
            .parent()
            .ok_or(SandboxError::InvalidInput)?
            .to_owned();
        if profiles.file_name() != Some(std::ffi::OsStr::new("profiles"))
            || !organization.file_name().is_some_and(uuid_component)
            || organizations.file_name() != Some(std::ffi::OsStr::new("organizations"))
            || data_root == Path::new("/")
            || [
                "/usr", "/bin", "/lib", "/lib64", "/etc", "/dev", "/proc", "/sys",
            ]
            .iter()
            .any(|runtime| data_root.starts_with(runtime))
        {
            return Err(SandboxError::InvalidInput);
        }
        Ok(Self {
            home,
            config,
            workspace,
            data_root,
        })
    }
}

pub struct Launch {
    pub paths: ProfilePaths,
    pub driver: String,
    pub arguments: Vec<OsString>,
}

pub fn parse_launch(args: &[OsString]) -> Result<Launch> {
    if args.len() < 8
        || args[0] != "--home"
        || args[2] != "--config"
        || args[4] != "--workspace"
        || args[6] != "--"
    {
        return Err(SandboxError::InvalidInput);
    }
    let driver = args[7].to_str().ok_or(SandboxError::InvalidInput)?;
    if matches!(driver, "claude" | "codex" | "agy") {
        // Existing fixed CLI launchers have their own bounded argv policies.
    } else if driver == "botbook-acp-agent" && args.len() == 9 && args[8] == "--stdio" {
        // The only ACP identity is operator-provisioned and has one fixed transport argument.
    } else {
        return Err(SandboxError::InvalidInput);
    }
    Ok(Launch {
        paths: ProfilePaths::validate(
            PathBuf::from(&args[1]),
            PathBuf::from(&args[3]),
            PathBuf::from(&args[5]),
        )?,
        driver: driver.into(),
        arguments: args[8..].to_vec(),
    })
}

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{launch, probe, probe_child};

#[cfg(target_os = "linux")]
pub use linux::check_acp_executable;

#[cfg(not(target_os = "linux"))]
pub fn check_acp_executable() -> Result<()> {
    Err(SandboxError::Unavailable)
}

#[cfg(not(target_os = "linux"))]
pub fn launch(_request: Launch) -> Result<()> {
    Err(SandboxError::Unavailable)
}
#[cfg(not(target_os = "linux"))]
pub fn probe() -> Result<()> {
    Err(SandboxError::Unavailable)
}
#[cfg(not(target_os = "linux"))]
pub fn probe_child(_root: &Path) -> Result<()> {
    Err(SandboxError::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, ProfilePaths) {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let base = root.join("organizations/11111111-1111-4111-8111-111111111111/profiles/22222222-2222-4222-8222-222222222222");
        for name in ["home", "config", "workspace"] {
            fs::create_dir_all(base.join(name)).unwrap();
        }
        let paths = ProfilePaths::validate(
            base.join("home"),
            base.join("config"),
            base.join("workspace"),
        )
        .unwrap();
        (temporary, paths)
    }
    #[test]
    fn paths_must_be_one_existing_profile_with_no_traversal() {
        let (_temporary, paths) = fixture();
        assert!(
            ProfilePaths::validate(
                paths.data_root.clone(),
                paths.config.clone(),
                paths.workspace.clone()
            )
            .is_err()
        );
        assert!(
            ProfilePaths::validate(
                paths.home.join(".."),
                paths.config.clone(),
                paths.workspace.clone()
            )
            .is_err()
        );
        assert!(
            ProfilePaths::validate(
                paths.home.clone(),
                paths.home.clone(),
                paths.workspace.clone()
            )
            .is_err()
        );
        let other = paths.config.parent().unwrap().join("other");
        fs::create_dir(&other).unwrap();
        assert!(
            ProfilePaths::validate(paths.home.clone(), other, paths.workspace.clone()).is_err()
        );
    }
    #[cfg(unix)]
    #[test]
    fn symbolic_links_in_profile_paths_are_rejected() {
        let (_temporary, paths) = fixture();
        let saved = paths.home.with_file_name("saved-home");
        fs::rename(&paths.home, &saved).unwrap();
        std::os::unix::fs::symlink(&saved, &paths.home).unwrap();
        assert!(ProfilePaths::validate(paths.home, paths.config, paths.workspace).is_err());
    }
    #[test]
    fn arbitrary_driver_and_malformed_argv_are_rejected() {
        let (_temporary, paths) = fixture();
        let mut args = vec![
            "--home".into(),
            paths.home.into_os_string(),
            "--config".into(),
            paths.config.into_os_string(),
            "--workspace".into(),
            paths.workspace.into_os_string(),
            "--".into(),
            "sh".into(),
        ];
        assert!(parse_launch(&args).is_err());
        args[7] = "claude".into();
        assert!(parse_launch(&args).is_ok());
        args[7] = "agy".into();
        assert!(parse_launch(&args).is_ok());
        args[7] = "botbook-acp-agent".into();
        assert!(parse_launch(&args).is_err());
        args.push("--stdio".into());
        assert!(parse_launch(&args).is_ok());
        args.push("--unsafe-extra".into());
        assert!(parse_launch(&args).is_err());
        args[0] = "--other".into();
        assert!(parse_launch(&args).is_err());
    }
    #[cfg(not(target_os = "linux"))]
    #[test]
    fn unsupported_platform_has_no_fallback() {
        assert!(matches!(probe(), Err(SandboxError::Unavailable)));
    }
}
