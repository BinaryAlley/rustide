//! The [`SettingsLock`] type.

use std::{
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
    thread,
};

/// The name of the lock file in the settings folder. It exists only while a lock is held, or after a crash, which does no harm.
const LOCK_FILE_NAME: &str = "settings.lock";

/// How often the lock file is opened again after another holder gave it up or while Windows is removing it, which refuses access for a moment. Reaching the end
/// means that the file is not a lock file of ours, or that access stays refused.
const ATTEMPT_COUNT: usize = 1_000;

/// The right to change the files in the settings folder, which one thread of all Rustide processes has at a time. Dropping it gives the right up.
///
/// The operating system holds the lock on an open file, so it ends with the process, however that ends. The file is removed when the lock is given up. Who
/// already waits for it then gets the lock on a file that nobody else can open any more, and has to take the next one. An empty file is a valid one; the holder
/// writes into it after removing it, to tell those who wait.
#[derive(Debug)]
#[must_use]
pub(crate) struct SettingsLock {
    /// The locked file.
    file: File,
    /// Where it is.
    path: PathBuf,
}

impl SettingsLock {
    /// Waits until nobody else holds the lock of `folder`, which exists, and takes it.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the lock file cannot be created or locked, and an error of its own when a file that is not ours has its name.
    pub(crate) fn take(folder: &Path) -> io::Result<Self> {
        let path = folder.join(LOCK_FILE_NAME);
        let mut refusal = None;
        for _ in 0..ATTEMPT_COUNT {
            let file = match OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&path) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                    refusal = Some(error);
                    thread::yield_now();
                    continue;
                }
                Err(error) => return Err(error),
            };
            refusal = None;
            file.lock()?;
            if file.metadata()?.len() == 0 {
                return Ok(Self { file, path });
            }
        }
        Err(refusal.unwrap_or_else(|| io::Error::other(format!("{LOCK_FILE_NAME} was not made by Rustide"))))
    }
}

impl Drop for SettingsLock {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.path).and_then(|()| self.file.set_len(1)) {
            tracing::warn!(%error, path = ?self.path, "the lock of the settings file could not be removed");
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/settings_lock.rs"]
mod tests;
