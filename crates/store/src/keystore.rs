//! Private DATA_DIR key, atomically published before any encrypted state is written.
use super::storage;
use botbook_auth::crypto::VaultKey;
use botbook_core::{Error, Result, Uuid};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::Path,
    sync::Arc,
};

pub(super) fn load(root: &Path) -> Result<Arc<VaultKey>> {
    let path = root.join("vault.key");
    let required = root.join("vault-key.required");
    if let Ok(metadata) = fs::symlink_metadata(&path) {
        if !metadata.file_type().is_file() {
            return Err(Error::Storage);
        }
    } else if required.exists() {
        return Err(Error::Storage);
    }
    if !path.exists() {
        let key = VaultKey::generate()?;
        let temporary = root.join(format!(".vault-{}.tmp", Uuid::new_v4()));
        let result = (|| -> Result<()> {
            let mut options = OpenOptions::new();
            options.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&temporary).map_err(storage)?;
            file.write_all(key.expose_bytes()).map_err(storage)?;
            file.sync_all().map_err(storage)?;
            match fs::hard_link(&temporary, &path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
                Err(error) => Err(storage(error)),
            }
        })();
        let cleanup = fs::remove_file(&temporary);
        result?;
        cleanup.map_err(storage)?;
        #[cfg(unix)]
        {
            fs::File::open(root)
                .and_then(|file| file.sync_all())
                .map_err(storage)?;
        }
    }
    let mut bytes = zeroize::Zeroizing::new(Vec::new());
    fs::File::open(&path)
        .map_err(storage)?
        .take(33)
        .read_to_end(&mut bytes)
        .map_err(storage)?;
    let key = VaultKey::from_bytes(&bytes)?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    match options.open(&required) {
        Ok(mut file) => {
            file.write_all(b"1").map_err(storage)?;
            file.sync_all().map_err(storage)?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(storage(error)),
    }
    Ok(Arc::new(key))
}
