//! Local deployment state and exclusive daemon lifecycle lock.
use botbook_core::{Error, Result, Secret, Uuid};
use botbook_store::Store;
use std::{
    fs::{File, OpenOptions},
    path::PathBuf,
};

pub fn store() -> Result<Store> {
    let root = std::env::var_os("DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/data"));
    Store::new(root)
}
pub fn lock(store: &Store) -> Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).read(true).write(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options
        .open(store.root().join("daemon.lock"))
        .map_err(|_| Error::Storage)?;
    fs2::FileExt::try_lock_exclusive(&file).map_err(|_| Error::Conflict)?;
    Ok(file)
}
pub fn primary_org(store: &Store) -> Result<Uuid> {
    let data = std::fs::read(store.root().join("organization.json")).map_err(|_| Error::Storage)?;
    serde_json::from_slice(&data).map_err(|_| Error::Storage)
}

pub mod routing;
pub mod telegram;

/// Local first-run initialization; publish non-secret metadata atomically while holding daemon lock.
pub fn initialize(
    store: &Store,
    name: &str,
    owner: &str,
    password: &Secret,
) -> Result<(Uuid, Secret)> {
    use std::io::Write;
    let _lock = lock(store)?;
    let destination = store.root().join("organization.json");
    if std::fs::symlink_metadata(&destination).is_ok() {
        return Err(Error::Conflict);
    }
    let (org, token) = store.bootstrap(name, owner, password)?;
    let bytes = serde_json::to_vec(&org).map_err(|_| Error::Storage)?;
    let temporary = store.root().join(format!(".organization-{org}.tmp"));
    let outcome = (|| -> Result<()> {
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary).map_err(|_| Error::Storage)?;
        file.write_all(&bytes).map_err(|_| Error::Storage)?;
        file.sync_all().map_err(|_| Error::Storage)?;
        std::fs::hard_link(&temporary, &destination).map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                Error::Conflict
            } else {
                Error::Storage
            }
        })?;
        Ok(())
    })();
    let cleanup = std::fs::remove_file(&temporary);
    outcome?;
    cleanup.map_err(|_| Error::Storage)?;
    #[cfg(unix)]
    {
        File::open(store.root())
            .and_then(|file| file.sync_all())
            .map_err(|_| Error::Storage)?;
    }
    Ok((org, token))
}

pub mod channel_supervisor;
pub mod collaboration_worker;
pub mod diagnostic_worker;

/// Install in executable entry points only. Never format a panic's untrusted payload.
pub fn install_panic_diagnostics(store: &Store) {
    let diagnostics = store.diagnostics();
    std::panic::set_hook(Box::new(move |_| {
        diagnostics.record(
            botbook_core::diagnostics::DiagnosticKind::Panic,
            botbook_core::diagnostics::Severity::Error,
            None,
            None,
            None,
        );
        eprintln!("{{\"kind\":\"panic\",\"details\":\"redacted\"}}");
    }));
}
pub mod wizard;
