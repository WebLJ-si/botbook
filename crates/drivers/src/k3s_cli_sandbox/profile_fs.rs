//! The server's access to files in a profile's folders, which the profile's sandbox pod can write.
//! A pod can put a link or a pipe where the server expects its own file, and the server sees far
//! more of the disk than the pod does. So neither such a folder (`workspace`, `config`) nor
//! anything below it is followed. The pod mounts the profile folder itself and therefore cannot
//! replace what leads to it.
use nix::{
    errno::Errno,
    fcntl::{OFlag, open, openat, renameat},
    sys::stat::{Mode, mkdirat},
    unistd::{UnlinkatFlags, unlinkat},
};
use std::{
    ffi::OsStr,
    fs::File,
    io::{self, Write},
    os::fd::OwnedFd,
    path::Path,
};

fn directory() -> OFlag {
    OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC
}

/// An opened real folder. The names given to it are plain file names.
pub(super) struct Folder(OwnedFd);

impl Folder {
    /// A folder directly inside a profile folder.
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        Ok(Self(open(path, directory(), Mode::empty())?))
    }

    /// The sub-folder `name`, created when nothing has that name yet.
    pub(super) fn child(&self, name: &str) -> io::Result<Self> {
        match mkdirat(&self.0, name, Mode::S_IRWXU) {
            Ok(()) | Err(Errno::EEXIST) => {}
            Err(error) => return Err(error.into()),
        }
        Ok(Self(openat(&self.0, name, directory(), Mode::empty())?))
    }

    fn file(&self, name: &OsStr, flags: OFlag) -> io::Result<File> {
        // Non-blocking, so that a pipe put there cannot hold the server.
        let flags = flags | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC;
        let file = File::from(openat(&self.0, name, flags, Mode::S_IRUSR | Mode::S_IWUSR)?);
        if !file.metadata()?.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(file)
    }

    pub(super) fn reader(&self, name: impl AsRef<OsStr>) -> io::Result<File> {
        self.file(name.as_ref(), OFlag::O_RDONLY)
    }

    pub(super) fn write(&self, name: impl AsRef<OsStr>, bytes: &[u8]) -> io::Result<File> {
        let flags = OFlag::O_WRONLY | OFlag::O_CREAT | OFlag::O_TRUNC;
        let mut file = self.file(name.as_ref(), flags)?;
        file.write_all(bytes)?;
        Ok(file)
    }

    pub(super) fn remove(&self, name: impl AsRef<OsStr>) -> io::Result<()> {
        Ok(unlinkat(
            &self.0,
            name.as_ref(),
            UnlinkatFlags::NoRemoveDir,
        )?)
    }

    pub(super) fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        Ok(renameat(&self.0, from, &self.0, to)?)
    }
}

/// `path` names a file directly in a profile's `workspace` or `config` folder.
fn split(path: &Path) -> io::Result<(Folder, &OsStr)> {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    Ok((Folder::open(parent)?, name))
}

pub(super) fn reader(path: &Path) -> io::Result<File> {
    let (folder, name) = split(path)?;
    folder.reader(name)
}

pub(super) fn write(path: &Path, bytes: &[u8]) -> io::Result<File> {
    let (folder, name) = split(path)?;
    folder.write(name, bytes)
}

pub(super) fn remove(path: &Path) -> io::Result<()> {
    let (folder, name) = split(path)?;
    folder.remove(name)
}
