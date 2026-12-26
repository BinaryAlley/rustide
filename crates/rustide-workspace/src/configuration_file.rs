//! The [`ConfigurationFile`] type.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use rustide_platform::{SaveRecovery, UnfinishedSave};
use rustide_text::TextEncoding;
use serde_json::{Map, Value};

use crate::{ConfigurationFileError, RecoveredSave, TextFile, folder_lock::FolderLock};

/// The name of the number in a file that says how it is to be read (ADR 0008).
pub(crate) const FORMAT: &str = "format";

/// The name of the lock file in the folder.
const LOCK_FILE_NAME: &str = "settings.lock";

/// What some editors write at the start of a UTF-8 file.
const BYTE_ORDER_MARK: &[u8] = "\u{feff}".as_bytes();

/// The names and values in a file, or what is wrong with it when it makes no sense.
type Content = Result<Map<String, Value>, String>;

/// A file in the folder of the user's configuration, which holds one JSON object and outlives every version of Rustide (ADR 0004, ADR 0008). Several Rustides
/// can use it at once.
///
/// Reading and writing block, so they run on a background thread, never on the user interface thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConfigurationFile {
    /// Which of the files it is.
    kind: ConfigurationFileKind,
    /// The folder the file is in.
    folder: PathBuf,
    /// The file.
    path: PathBuf,
}

impl ConfigurationFile {
    /// Names the file of this `kind` in `folder`, where neither has to exist.
    pub(crate) fn new(kind: ConfigurationFileKind, folder: PathBuf) -> Self {
        let path = folder.join(kind.name());
        Self { kind, folder, path }
    }

    /// Returns where the file is.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Finishes the saves of the file that were cut off (FILECMD-042), and returns what became of each. [`Self::read`] and [`Self::change`] do it too, but do
    /// not tell it.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigurationFileError::Unreadable`] when the folder cannot be read, and [`ConfigurationFileError::Unwritable`] when it cannot be locked.
    pub(crate) fn finish_saves(&self) -> Result<Vec<RecoveredSave>, ConfigurationFileError> {
        if self.unfinished_saves()?.is_empty() {
            return Ok(Vec::new());
        }
        let _lock = self.lock()?;
        let finished = self.unfinished_saves()?.into_iter().map(|save| RecoveredSave::of(&save));
        Ok(finished.filter(|save| save.recovery != SaveRecovery::Gone).collect())
    }

    /// Reads the names and values in the file. Without a file, and in an empty one, there are none.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigurationFileError::Unreadable`] when the file cannot be read, or is missing because a save was cut off whose text is not complete;
    /// [`ConfigurationFileError::Broken`] when it makes no sense, after which it has another name; and [`ConfigurationFileError::Unwritable`] when it makes
    /// none and cannot be renamed either.
    pub(crate) fn read(&self) -> Result<Map<String, Value>, ConfigurationFileError> {
        if self.unfinished_saves()?.is_empty()
            && let Some(Ok(values)) = self.load_unless_cut_off()?
        {
            return Ok(values);
        }
        // Another instance may have dealt with the save or the broken file meanwhile, so what is there now counts.
        let _lock = self.lock()?;
        self.restore()?;
        self.load_or_keep_aside()
    }

    /// Returns the names and values in the file as it is now, and nothing when it cannot be read or makes no sense. Unlike [`Self::read`] it leaves a broken
    /// file where it is, because somebody may be writing it at this moment. For the same reason it returns nothing when the file is missing and there is a
    /// save that was cut off or is running, whose values are not known here.
    pub(crate) fn peek(&self) -> Option<Map<String, Value>> {
        self.load_unless_cut_off().ok().flatten().and_then(Result::ok)
    }

    /// Lets `change` change the names and values that are in the file now, whoever wrote them. A new file takes the place of the old one in one step. A file
    /// that makes no sense is kept under another name first.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigurationFileError::Unwritable`] when the folder or a file in it cannot be written; [`ConfigurationFileError::Unreadable`] when there is
    /// a file that cannot be read, or that is missing because a save was cut off whose text is not complete; and the error of `change`. Either way the file is
    /// as it was.
    pub(crate) fn change<Error>(&self, change: impl FnOnce(&mut Map<String, Value>) -> Result<(), Error>) -> Result<(), Error>
    where
        Error: From<ConfigurationFileError>,
    {
        fs::create_dir_all(&self.folder).map_err(|error| unwritable(&self.folder, &error))?;
        let _lock = self.lock()?;
        self.restore()?;
        let mut values = match self.load_or_keep_aside() {
            Err(error @ ConfigurationFileError::Broken { .. }) => {
                tracing::warn!(%error, "a new file is started");
                Map::new()
            }
            read => read?,
        };
        change(&mut values)?;
        let text = serde_json::to_string_pretty(&values).map_err(|error| unwritable(&self.path, &error.into()))?;
        TextFile::write(&self.path, &format!("{text}\n"), TextEncoding::Utf8)
            .map_err(|error| ConfigurationFileError::Unwritable { path: self.path.clone(), reason: error.reason() })?;
        Ok(())
    }

    /// Gives the file another name, as one that makes no sense gets it, when `is_meant` says so of what it holds now. Returns the new name, or `None` when the
    /// file stays.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigurationFileError::Unwritable`] when the folder cannot be locked or the file cannot be renamed, and
    /// [`ConfigurationFileError::Unreadable`] when it cannot be read.
    pub(crate) fn set_aside(&self, is_meant: impl FnOnce(Map<String, Value>) -> bool) -> Result<Option<PathBuf>, ConfigurationFileError> {
        let _lock = self.lock()?;
        self.restore()?;
        match self.load()? {
            Some(Ok(values)) => is_meant(values).then(|| self.keep_aside()).transpose(),
            Some(Err(_)) | None => Ok(None),
        }
    }

    /// Waits until no other instance changes the settings folder, and keeps them from it until the result is dropped.
    fn lock(&self) -> Result<FolderLock, ConfigurationFileError> {
        FolderLock::take(&self.folder, LOCK_FILE_NAME).map_err(|error| unwritable(&self.folder, &error))
    }

    /// Returns the saves of the file that were cut off or are running.
    fn unfinished_saves(&self) -> Result<Vec<UnfinishedSave>, ConfigurationFileError> {
        UnfinishedSave::of_file(&self.path).map_err(|error| self.unreadable(error.to_string()))
    }

    /// Finishes the saves of the file that were cut off, for a caller that holds the lock and wants to use the file.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigurationFileError::Unreadable`] when there was a file and nothing is left of it but a save that cannot be finished. It must not count as
    /// empty then, or what it held would be lost with the next save.
    fn restore(&self) -> Result<(), ConfigurationFileError> {
        let mut left = None;
        for save in self.unfinished_saves()? {
            let recovery = save.recover();
            if !save.is_for_new_file() && !matches!(recovery, SaveRecovery::Finished | SaveRecovery::Gone) {
                left.get_or_insert_with(|| save.temporary_path().display().to_string());
            }
        }
        match left {
            Some(temporary) if !self.path.exists() => {
                Err(self.unreadable(format!("the file is missing because its last save was interrupted, and that cannot be finished from {temporary}")))
            }
            Some(_) | None => Ok(()),
        }
    }

    /// Returns what [`Self::read`] does, for a caller that holds the lock.
    fn load_or_keep_aside(&self) -> Result<Map<String, Value>, ConfigurationFileError> {
        self.load()?.unwrap_or_else(|| Ok(Map::new())).or_else(|reason| {
            let kept_as = self.keep_aside()?;
            Err(ConfigurationFileError::Broken { path: self.path.clone(), kept_as, reason })
        })
    }

    /// Gives the file the name of one that makes no sense, in place of an earlier one, and returns it. The caller holds the lock.
    fn keep_aside(&self) -> Result<PathBuf, ConfigurationFileError> {
        let kept_as = self.folder.join(self.kind.broken_name());
        fs::rename(&self.path, &kept_as).map_err(|error| unwritable(&kept_as, &error))?;
        Ok(kept_as)
    }

    /// Returns what [`Self::load`] does, with no names for a missing file, and `None` when it is missing because of a save that was cut off or is running.
    fn load_unless_cut_off(&self) -> Result<Option<Content>, ConfigurationFileError> {
        if let Some(loaded) = self.load()? {
            return Ok(Some(loaded));
        }
        if !self.unfinished_saves()?.is_empty() {
            return Ok(None);
        }
        // A save can have ended between the two looks.
        Ok(Some(self.load()?.unwrap_or_else(|| Ok(Map::new()))))
    }

    /// Returns the names and values in the file, or what is wrong with it when it makes no sense. It is `None` when there is no file.
    fn load(&self) -> Result<Option<Content>, ConfigurationFileError> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(self.unreadable(error.to_string())),
        };
        let text = bytes.strip_prefix(BYTE_ORDER_MARK).unwrap_or(&bytes).trim_ascii();
        if text.is_empty() {
            return Ok(Some(Ok(Map::new())));
        }
        let parsed = serde_json::from_slice(text).map_err(|error| error.to_string());
        Ok(Some(parsed.and_then(|values| self.kind.check(&values).map(|()| values))))
    }

    /// Returns the error for the file, which could not be read because of `reason`.
    fn unreadable(&self, reason: String) -> ConfigurationFileError {
        ConfigurationFileError::Unreadable { path: self.path.clone(), reason }
    }
}

/// Which of the files in the folder of the user's configuration a [`ConfigurationFile`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConfigurationFileKind {
    /// Which solutions were open last ([`crate::RecentSolutionsFile`]).
    RecentSolutions,
    /// What the user chose ([`crate::SettingsFile`]).
    Settings,
    /// Where the windows are ([`crate::WindowLayoutFile`]).
    WindowLayout,
    /// The configurations and platforms chosen last for each solution ([`crate::RememberedConfigurationsFile`]).
    RememberedConfigurations,
    /// The breakpoints of each solution ([`crate::BreakpointsFile`]).
    Breakpoints,
    /// What was chosen for the projects that were created last ([`crate::ProjectChoicesFile`]).
    ProjectChoices,
}

impl ConfigurationFileKind {
    /// Returns the name of the file.
    const fn name(self) -> &'static str {
        match self {
            Self::RecentSolutions => "recent-solutions.json",
            Self::Settings => "settings.json",
            Self::WindowLayout => "window-layout.json",
            Self::RememberedConfigurations => "solution-configurations.json",
            Self::Breakpoints => "breakpoints.json",
            Self::ProjectChoices => "new-project.json",
        }
    }

    /// Returns the name under which a file is kept that makes no sense.
    const fn broken_name(self) -> &'static str {
        match self {
            Self::RecentSolutions => "recent-solutions.broken.json",
            Self::Settings => "settings.broken.json",
            Self::WindowLayout => "window-layout.broken.json",
            Self::RememberedConfigurations => "solution-configurations.broken.json",
            Self::Breakpoints => "breakpoints.broken.json",
            Self::ProjectChoices => "new-project.broken.json",
        }
    }

    /// Returns what is wrong with a file that holds `values`, if they are not what such a file can hold.
    fn check(self, values: &Map<String, Value>) -> Result<(), String> {
        match self {
            Self::Settings => Ok(()),
            Self::RecentSolutions | Self::WindowLayout | Self::RememberedConfigurations | Self::Breakpoints | Self::ProjectChoices => {
                match values.get(FORMAT) {
                    Some(format) if format.as_u64().is_some_and(|number| number > 0) => Ok(()),
                    Some(format) => Err(format!("{format} is no format that a Rustide has written")),
                    None => Err("it does not say its format".to_owned()),
                }
            }
        }
    }
}

/// Takes the number of the format out of `kept`, and returns it when it is higher than `current`, so that a newer Rustide wrote the file.
pub(crate) fn take_newer_format(kept: &mut Map<String, Value>, current: u64) -> Option<u64> {
    kept.remove(FORMAT).and_then(|format| format.as_u64()).filter(|format| *format > current)
}

/// Returns the error for `path`, which could not be written because of `error`.
fn unwritable(path: &Path, error: &io::Error) -> ConfigurationFileError {
    ConfigurationFileError::Unwritable { path: path.to_path_buf(), reason: error.to_string() }
}
