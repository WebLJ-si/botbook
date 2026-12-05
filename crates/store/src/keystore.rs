//! Private DATA_DIR key, atomically published before any encrypted state is written.
use super::storage;
use botbook_auth::crypto::VaultKey;
use botbook_core::{Error, Result, Secret, Uuid};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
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

impl super::Store {
    /// The password of one desktop's own sign-in: a keyed hash of its name, so nothing new is
    /// stored and it stays the same across restarts and restores of this DATA_DIR.
    pub fn desktop_password(&self, desktop: &str) -> Result<Secret> {
        let mut mac =
            Hmac::<Sha256>::new_from_slice(self.key.expose_bytes()).map_err(|_| Error::Storage)?;
        mac.update(b"botbook.desktop-password.v1\0");
        mac.update(desktop.as_bytes());
        let tag = mac.finalize().into_bytes();
        Ok(Secret::new(
            tag.iter().take(12).map(|b| format!("{b:02x}")).collect(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use crate::Store;

    #[test]
    fn a_desktop_password_is_stable_and_differs_per_desktop_and_installation() {
        let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let password = |dir: &tempfile::TempDir, name: &str| {
            let store = Store::new(dir.path()).unwrap();
            store.desktop_password(name).unwrap().expose().to_owned()
        };
        let first = password(&one, "botbook-desktop-a");
        assert_eq!(first.len(), 24);
        assert_eq!(password(&one, "botbook-desktop-a"), first);
        assert_ne!(password(&one, "botbook-desktop-b"), first);
        assert_ne!(password(&two, "botbook-desktop-a"), first);
    }
}
