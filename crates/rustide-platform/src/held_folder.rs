//! The [`HeldFolder`] type.

use std::{
    ffi::OsStr,
    fs::{self, File, TryLockError},
    hash::{BuildHasher as _, RandomState},
    io,
    path::{Path, PathBuf},
};

use crate::{
    private_folder::{create_new_private_folder, create_private_folder},
    whole_file::system::{is_at, open_lock_file},
};

/// How many names are tried. Two names are as good as never the same, so more than a few tries mean that something else is wrong.
const MOST_TRIES: usize = 8;

/// A folder that this process has for itself for as long as this lives. Everybody else can see that, and once the process has ended, however that happened,
/// somebody else can take the folder.
///
/// The operating system holds a lock on a file in the folder and ends it with the process. So neither a time nor the number of a process, which another one can
/// get later, has to be trusted. Programs that this process starts do not hold the folder. Dropping this gives the folder up and leaves it as it is.
#[derive(Debug)]
#[must_use]
pub struct HeldFolder {
    /// The folder.
    path: PathBuf,
    /// The locked file in it.
    lock: File,
}

impl HeldFolder {
    /// The name of the file in the folder that is locked. What is in it means nothing.
    pub const LOCK_FILE_NAME: &str = "in-use.lock";

    /// Creates a folder with a new name in `parent`, which is created too when it is missing, and holds it. Only this user can look into new folders; on
    /// Windows they have the access rights of the folder that they are in.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`io::ErrorKind::NotADirectory`] when `parent` is a link, and otherwise that of the operating system when a folder cannot
    /// be created or this disk has no locks.
    pub fn create_in(parent: &Path) -> io::Result<Self> {
        create_private_folder(parent)?;
        if !is_folder(parent)? {
            return Err(io::Error::new(io::ErrorKind::NotADirectory, "this is a link and no folder"));
        }
        let random = RandomState::new();
        for attempt in 0..MOST_TRIES {
            match Self::create_at(&parent.join(format!("{:016x}", random.hash_one(attempt)))) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                created => {
                    if let Some(held) = created? {
                        return Ok(held);
                    }
                }
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    /// Creates the folder at `path`, into which only this user can look, and holds it. It returns `None` when somebody who clears away empty folders was faster
    /// and has it: then it is theirs.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`io::ErrorKind::AlreadyExists`] when anything is at `path`, and otherwise that of the operating system when the folder
    /// cannot be created, its parent is missing or this disk has no locks.
    pub fn create_at(path: &Path) -> io::Result<Option<Self>> {
        create_new_private_folder(path)?;
        Self::take(path)
    }

    /// Holds the folder at `path`, or returns `None` when somebody else does, this process included, or there is no folder. A link is none.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when nobody can tell whether the folder is held. It has to count as held then.
    pub fn take(path: &Path) -> io::Result<Option<Self>> {
        let lock_path = path.join(Self::LOCK_FILE_NAME);
        if !is_folder(path)? {
            return Ok(None);
        }
        if fs::symlink_metadata(&lock_path).is_ok_and(|metadata| !metadata.is_file()) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "something else has the name of the file that is locked"));
        }
        let lock = match open_lock_file(&lock_path) {
            Ok(Some(file)) => file,
            Ok(None) => return Ok(None),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        match lock.try_lock() {
            // Whoever held the folder may have deleted it just before the lock.
            Ok(()) => Ok(is_at(&lock, &lock_path)?.then(|| Self { path: path.to_path_buf(), lock })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }

    /// Returns where the folder is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns whether others can still see that the folder is held. They cannot when somebody has deleted it or the locked file.
    pub fn is_in_place(&self) -> bool {
        is_at(&self.lock, &self.path.join(Self::LOCK_FILE_NAME)).unwrap_or(false)
    }

    /// Deletes the folder, in which nothing is left.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`io::ErrorKind::DirectoryNotEmpty`] when something else is in it, after which everything is as it was, and otherwise that
    /// of the operating system. The folder is not held any more then.
    pub fn remove(self) -> io::Result<()> {
        for entry in fs::read_dir(&self.path)? {
            if entry?.file_name() != OsStr::new(Self::LOCK_FILE_NAME) {
                return Err(io::ErrorKind::DirectoryNotEmpty.into());
            }
        }
        let lock_path = self.path.join(Self::LOCK_FILE_NAME);
        if cfg!(windows) {
            // The file cannot be deleted while it is open. Whoever takes the folder in between keeps it from being deleted in the same way.
            drop(self.lock);
            fs::remove_file(lock_path)?;
        } else {
            // Whoever waits for the lock must not get it on a file that is about to go.
            fs::remove_file(lock_path)?;
            drop(self.lock);
        }
        fs::remove_dir(&self.path)
    }
}

/// Returns whether there is a folder at `path` that is no link.
///
/// # Errors
///
/// Returns the error of the operating system when nobody can tell.
fn is_folder(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(metadata.is_dir()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}
