//! The [`SettingsFile`] type.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::{
    RecoveredSave, SettingsFileError,
    configuration_file::{ConfigurationFile, ConfigurationFileKind},
};

/// The file that keeps the user's settings from one run to the next: one JSON object from names to values, which people may edit (ADR 0004).
///
/// Reading and writing block, so they run on a background thread, never on the user interface thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsFile {
    /// The file.
    file: ConfigurationFile,
}

impl SettingsFile {
    /// Names the settings file in `folder`, where neither has to exist.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { file: ConfigurationFile::new(ConfigurationFileKind::Settings, folder.into()) }
    }

    /// Returns where the file is.
    pub fn path(&self) -> &Path {
        self.file.path()
    }

    /// Finishes the saves of the file that were cut off (FILECMD-042), and returns what became of each. [`Self::read`] and [`Self::write`] do it too, but do
    /// not tell it.
    ///
    /// # Errors
    ///
    /// Returns [`SettingsFileError::Unreadable`] when the folder cannot be read, and [`SettingsFileError::Unwritable`] when it cannot be locked.
    pub fn finish_saves(&self) -> Result<Vec<RecoveredSave>, SettingsFileError> {
        Ok(self.file.finish_saves()?)
    }

    /// Reads the names and values in the file. Without a file, and in an empty one, there are none.
    ///
    /// # Errors
    ///
    /// Returns [`SettingsFileError::Unreadable`] when the file cannot be read, or is missing because a save was cut off whose text is not complete;
    /// [`SettingsFileError::Broken`] when it does not hold a JSON object, after which it has another name; and [`SettingsFileError::Unwritable`] when it does
    /// not and cannot be renamed either.
    pub fn read(&self) -> Result<Map<String, Value>, SettingsFileError> {
        Ok(self.file.read()?)
    }

    /// Returns the names and values in the file as it is now, and nothing when it cannot be read or does not hold a JSON object. Unlike [`Self::read`] it
    /// leaves a broken file where it is, because somebody may be writing it at this moment. For the same reason it returns nothing when the file is missing and
    /// there is a save that was cut off or is running, whose values are not known here.
    pub fn peek(&self) -> Option<Map<String, Value>> {
        self.file.peek()
    }

    /// Gives the names in `changes` their values and leaves every other name in the file as it is now, whoever wrote it. A new file takes the place of the old
    /// one in one step. A file that does not hold a JSON object is kept under another name first.
    ///
    /// # Errors
    ///
    /// Returns [`SettingsFileError::Unwritable`] when the folder or a file in it cannot be written, and [`SettingsFileError::Unreadable`] when there is a file
    /// that cannot be read, or that is missing because a save was cut off whose text is not complete. Either way the file is as it was.
    pub fn write(&self, changes: &Map<String, Value>) -> Result<(), SettingsFileError> {
        self.file.change(|values| {
            values.extend(changes.clone());
            Ok(())
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/settings_file.rs"]
mod tests;
