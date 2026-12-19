//! The [`SettingsFile`] type.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use rustide_text::TextEncoding;
use serde_json::{Map, Value};

use crate::{SettingsFileError, TextFile, TextFileError, settings_lock::SettingsLock};

/// The name of the settings file.
const FILE_NAME: &str = "settings.json";

/// The name a file that does not hold settings is kept under.
const BROKEN_FILE_NAME: &str = "settings.broken.json";

/// What some editors write at the start of a UTF-8 file.
const BYTE_ORDER_MARK: &[u8] = "\u{feff}".as_bytes();

/// The file that keeps the user's settings from one run to the next: one JSON object from names to values, which people may edit (ADR 0004).
///
/// Reading and writing block, so they run on a background thread, never on the user interface thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsFile {
    /// The folder the file is in.
    folder: PathBuf,
    /// The file.
    path: PathBuf,
}

impl SettingsFile {
    /// Names the settings file in `folder`, where neither has to exist.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        let folder = folder.into();
        let path = folder.join(FILE_NAME);
        Self { folder, path }
    }

    /// Returns where the file is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads the names and values in the file. Without a file, and in an empty one, there are none.
    ///
    /// # Errors
    ///
    /// Returns [`SettingsFileError::Unreadable`] when the file cannot be read; [`SettingsFileError::Broken`] when it does not hold a JSON object, after which
    /// it has another name; and [`SettingsFileError::Unwritable`] when it does not and cannot be renamed either.
    pub fn read(&self) -> Result<Map<String, Value>, SettingsFileError> {
        if let Ok(values) = self.load()? {
            return Ok(values);
        }
        // Another instance may have dealt with the broken file meanwhile, so what is there now counts.
        let _lock = self.lock()?;
        self.load_or_keep_aside()
    }

    /// Returns the names and values in the file as it is now, and nothing when it cannot be read or does not hold a JSON object. Unlike [`Self::read`] it
    /// leaves a broken file where it is, because somebody may be writing it at this moment.
    pub fn peek(&self) -> Option<Map<String, Value>> {
        self.load().ok().and_then(Result::ok)
    }

    /// Gives the names in `changes` their values and leaves every other name in the file as it is now, whoever wrote it. A new file takes the place of the old
    /// one in one step. A file that does not hold a JSON object is kept under another name first.
    ///
    /// # Errors
    ///
    /// Returns [`SettingsFileError::Unwritable`] when the folder or a file in it cannot be written, and [`SettingsFileError::Unreadable`] when there is a file
    /// that cannot be read. Either way the file is as it was.
    pub fn write(&self, changes: &Map<String, Value>) -> Result<(), SettingsFileError> {
        fs::create_dir_all(&self.folder).map_err(|error| unwritable(&self.folder, &error))?;
        let _lock = self.lock()?;
        let mut values = match self.load_or_keep_aside() {
            Err(error @ SettingsFileError::Broken { .. }) => {
                tracing::warn!(%error, "a new settings file is started");
                Map::new()
            }
            read => read?,
        };
        values.extend(changes.clone());
        let text = serde_json::to_string_pretty(&values).map_err(|error| unwritable(&self.path, &error.into()))?;
        TextFile::write(&self.path, &format!("{text}\n"), TextEncoding::Utf8).map_err(|error| {
            let reason = match error {
                TextFileError::Unwritable { reason, .. } | TextFileError::Unreadable { reason, .. } => reason,
                TextFileError::NotText { source, .. } => source.to_string(),
            };
            SettingsFileError::Unwritable { path: self.path.clone(), reason }
        })
    }

    /// Waits until no other instance changes the settings folder, and keeps them from it until the result is dropped.
    fn lock(&self) -> Result<SettingsLock, SettingsFileError> {
        SettingsLock::take(&self.folder).map_err(|error| unwritable(&self.folder, &error))
    }

    /// Returns what [`Self::read`] does, for a caller that holds the lock.
    fn load_or_keep_aside(&self) -> Result<Map<String, Value>, SettingsFileError> {
        self.load()?.or_else(|reason| {
            let kept_as = self.folder.join(BROKEN_FILE_NAME);
            fs::rename(&self.path, &kept_as).map_err(|error| unwritable(&kept_as, &error))?;
            Err(SettingsFileError::Broken { path: self.path.clone(), kept_as, reason })
        })
    }

    /// Returns the names and values in the file, or what is wrong with it when it does not hold a JSON object.
    fn load(&self) -> Result<Result<Map<String, Value>, String>, SettingsFileError> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Ok(Map::new())),
            Err(error) => return Err(SettingsFileError::Unreadable { path: self.path.clone(), reason: error.to_string() }),
        };
        let text = bytes.strip_prefix(BYTE_ORDER_MARK).unwrap_or(&bytes).trim_ascii();
        if text.is_empty() {
            return Ok(Ok(Map::new()));
        }
        Ok(serde_json::from_slice(text).map_err(|error| error.to_string()))
    }
}

/// Returns the error for `path`, which could not be written because of `error`.
fn unwritable(path: &Path, error: &io::Error) -> SettingsFileError {
    SettingsFileError::Unwritable { path: path.to_path_buf(), reason: error.to_string() }
}

#[cfg(test)]
#[path = "../tests/unit/settings_file.rs"]
mod tests;
