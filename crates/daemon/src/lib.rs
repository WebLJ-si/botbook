//! Local deployment state and exclusive daemon lifecycle lock.
use botbook_core::{Error, Result, Uuid};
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
