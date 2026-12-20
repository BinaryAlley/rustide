//! The [`WindowLayoutFile`] type.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::{
    WindowLayoutFileError,
    configuration_file::{ConfigurationFile, ConfigurationFileKind, FORMAT},
};

/// The format that this Rustide reads and writes. It goes up only when an older Rustide would misread the file (ADR 0008).
const CURRENT_FORMAT: u64 = 1;

/// The file that keeps from one run to the next where the windows are: one JSON object with the number of its format and sections that are each complete in
/// themselves (ADR 0008). What is in a section is up to those who keep something there.
///
/// Reading and writing block, so they run on a background thread, never on the user interface thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowLayoutFile {
    /// The file.
    file: ConfigurationFile,
}

impl WindowLayoutFile {
    /// Names the file in `folder`, where neither has to exist.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { file: ConfigurationFile::new(ConfigurationFileKind::WindowLayout, folder.into()) }
    }

    /// Returns where the file is.
    pub fn path(&self) -> &Path {
        self.file.path()
    }

    /// Reads the sections in the file. Without a file, and in an empty one, there are none.
    ///
    /// # Errors
    ///
    /// Returns [`WindowLayoutFileError::Unreadable`] when the file cannot be read; [`WindowLayoutFileError::Broken`] when it is no window layout, after which
    /// it has another name; [`WindowLayoutFileError::Unwritable`] when it is none and cannot be renamed either; and [`WindowLayoutFileError::Newer`] when a
    /// newer Rustide wrote it.
    pub fn read(&self) -> Result<Map<String, Value>, WindowLayoutFileError> {
        let mut sections = self.file.read()?;
        self.take_format(&mut sections)?;
        Ok(sections)
    }

    /// Replaces each of `sections` as a whole and leaves every other one in the file as it is now, whoever wrote it. A new file takes the place of the old one
    /// in one step. A file that is no window layout is kept under another name first.
    ///
    /// # Errors
    ///
    /// Returns [`WindowLayoutFileError::Unwritable`] when the folder or a file in it cannot be written; [`WindowLayoutFileError::Unreadable`] when there is a
    /// file that cannot be read; and [`WindowLayoutFileError::Newer`] when a newer Rustide wrote it. Either way the file is as it was.
    pub fn write(&self, sections: &Map<String, Value>) -> Result<(), WindowLayoutFileError> {
        self.file.change(|kept| {
            self.take_format(kept)?;
            kept.extend(sections.clone());
            kept.insert(FORMAT.to_owned(), CURRENT_FORMAT.into());
            Ok(())
        })
    }

    /// Gives the file another name, because `sections`, which were read from it, cannot be. Returns that name. When the file holds something else by now,
    /// which another Rustide may have written, it stays, and the result is `None`.
    ///
    /// # Errors
    ///
    /// Returns [`WindowLayoutFileError::Unwritable`] when the file cannot be renamed, and [`WindowLayoutFileError::Unreadable`] when it cannot be read.
    pub fn set_aside(&self, sections: &Map<String, Value>) -> Result<Option<PathBuf>, WindowLayoutFileError> {
        Ok(self.file.set_aside(|mut kept| self.take_format(&mut kept).is_ok() && kept == *sections)?)
    }

    /// Takes the number of the format out of `kept`, which leaves the sections.
    ///
    /// # Errors
    ///
    /// Returns [`WindowLayoutFileError::Newer`] when it is higher than the one that this Rustide knows.
    fn take_format(&self, kept: &mut Map<String, Value>) -> Result<(), WindowLayoutFileError> {
        match kept.remove(FORMAT).and_then(|format| format.as_u64()) {
            Some(format) if format > CURRENT_FORMAT => Err(WindowLayoutFileError::Newer { path: self.path().to_path_buf(), format }),
            Some(_) | None => Ok(()),
        }
    }
}
