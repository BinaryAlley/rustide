//! The [`SolutionSaves`] type.

use std::{
    fs::{self, DirBuilder},
    io,
    path::Path,
};

use rustide_platform::{SavesFolder, hide_folder, replace_whole_file, write_whole_file, write_whole_file_through};
use rustide_text::{EncodingDetection, TextEncoding};

use crate::{FileChange, KnownText, TextFile, TextFileError};

/// The name of the hidden folder beside a solution file in which Rustide keeps what belongs to the solution (ADR 0007).
const HIDDEN_FOLDER_NAME: &str = ".rt";

/// The name of the folder in it for the temporary files of saves (SOLSTATE-010).
const SAVES_FOLDER_NAME: &str = "saves";

/// The name of the file that keeps the hidden folder out of Git, itself included.
const IGNORE_FILE_NAME: &str = ".gitignore";

/// What that file holds.
const IGNORE_EVERYTHING: &[u8] = b"*\n";

/// How files are saved while a solution is open: the temporary files of those in its folder are in `.rt/saves` beside the solution file, so that neither Git
/// nor other programs that watch the solution get to see them (FILECMD-044). Without a solution, and for other files, they are beside the file.
///
/// The folder is made by the first save that uses it. Cloning this is cheap enough for every save.
#[derive(Debug, Clone, Default)]
pub struct SolutionSaves {
    /// The folder for the temporary files, or `None` without a solution.
    folder: Option<SavesFolder>,
    /// How the encoding of a file is found that is changed on the disk.
    detection: EncodingDetection,
}

impl SolutionSaves {
    /// Names the folder for the solution at `solution_path`. Nothing is created.
    pub fn new(solution_path: &Path) -> Self {
        solution_path.parent().map_or_default(Self::in_folder)
    }

    /// Returns the same saves for files whose encoding `detection` finds.
    #[must_use]
    pub fn with_detection(self, detection: EncodingDetection) -> Self {
        Self { detection, ..self }
    }

    /// Returns how the encoding of a file is found that is changed on the disk.
    pub const fn detection(&self) -> EncodingDetection {
        self.detection
    }

    /// Returns the folder for the temporary files, if a solution is open.
    pub const fn folder(&self) -> Option<&SavesFolder> {
        self.folder.as_ref()
    }

    /// Writes `text` to the file at `path` in `encoding`, or creates it. Only the text changes: [`write_whole_file`] says what that means for a save that
    /// fails, for links and for the rights and attributes of the file (FILECMD-038). This blocks, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Unwritable`] when the file cannot be written, also because `encoding` lacks a character of `text` (ENCODING-011). Then it is as
    /// it was.
    pub fn write(&self, path: &Path, text: &str, encoding: TextEncoding) -> Result<(), TextFileError> {
        let content = encoded(path, text, encoding)?;
        let written = match self.folder_for(path) {
            Some(folder) => write_whole_file_through(folder, path, &content),
            None => write_whole_file(path, &content),
        };
        written.map_err(|error| unwritable(path, &error))
    }

    /// Makes `changes`, one after another, to the file at `path`, which is written once, as [`Self::write`] does it. A file that does not hold the text that
    /// each change expects is left alone, so that nothing is lost that another program has written, also while the new text is on its way to the disk.
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Changed`] when the file holds another text, and what [`TextFile::read`] and [`Self::write`] return. Then it is as it was.
    pub fn change(&self, path: &Path, changes: &[FileChange<'_>]) -> Result<(), TextFileError> {
        let Some(first) = changes.first() else {
            return TextFile::read_as(path, self.detection).map(drop);
        };
        let (file, bytes) = TextFile::read_expected(path, self.detection, first.expected)?;
        let edited = file.with_changes(path, changes)?;
        let content = encoded(path, &edited.text, edited.encoding)?;
        match replace_whole_file(self.folder_for(path), path, (&bytes, &content)) {
            Ok(true) => Ok(()),
            Ok(false) => Err(TextFileError::Changed { path: path.to_path_buf() }),
            Err(error) => Err(unwritable(path, &error)),
        }
    }

    /// Checks that the file at `path` holds the text `expected`, whichever choice about detecting UTF-8 it was read with (ENCODING-022).
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Changed`] when it holds another one, and what [`TextFile::read`] returns.
    pub fn check(&self, path: &Path, expected: &KnownText) -> Result<(), TextFileError> {
        TextFile::read_expected(path, self.detection, expected).map(drop)
    }

    /// Returns the folder for the temporary file of a save of the file at `path`, ready for that as far as possible, or `None` when it goes beside the file.
    fn folder_for(&self, path: &Path) -> Option<&SavesFolder> {
        let folder = self.folder.as_ref().filter(|folder| folder.serves(path))?;
        if let Err(error) = prepare(folder) {
            // The save goes beside the file then.
            tracing::debug!(%error, folder = %folder.path().display(), "the folder for saves cannot be used");
        }
        Some(folder)
    }

    /// Names the folder for the solutions whose files are in `solution_folder`.
    pub(crate) fn in_folder(solution_folder: &Path) -> Self {
        let path = solution_folder.join(HIDDEN_FOLDER_NAME).join(SAVES_FOLDER_NAME);
        Self { folder: Some(SavesFolder::new(solution_folder, &path)), ..Self::default() }
    }
}

/// Returns `text` as the bytes that the file at `path` gets in `encoding`.
///
/// # Errors
///
/// Returns [`TextFileError::Unwritable`] with the first character that the encoding does not have.
fn encoded(path: &Path, text: &str, encoding: TextEncoding) -> Result<Vec<u8>, TextFileError> {
    encoding.try_encode(text).map_err(|error| TextFileError::Unwritable { path: path.to_path_buf(), reason: error.to_string() })
}

/// Returns the error for the file at `path`, which could not be written because of `error`.
fn unwritable(path: &Path, error: &io::Error) -> TextFileError {
    TextFileError::Unwritable { path: path.to_path_buf(), reason: error.to_string() }
}

/// Makes `folder` and the hidden folder around it, as far as they are missing. A solution's folder that is gone is not made again (SOLSTATE-008), and nothing
/// is made behind a link (SOLSTATE-009).
///
/// # Errors
///
/// Returns the error of the operating system when something cannot be made.
fn prepare(folder: &SavesFolder) -> io::Result<()> {
    let hidden = folder.root().join(HIDDEN_FOLDER_NAME);
    let ignore_file = hidden.join(IGNORE_FILE_NAME);
    let is_ignored = || !fs::symlink_metadata(&ignore_file).is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
    if folder.is_usable() && is_ignored() {
        return Ok(());
    }
    if create_if_missing(&hidden)? {
        hide_folder(&hidden)?;
    }
    if !fs::symlink_metadata(&hidden)?.is_dir() {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    if !is_ignored() {
        write_whole_file(&ignore_file, IGNORE_EVERYTHING)?;
    }
    create_if_missing(folder.path()).map(drop)
}

/// Makes the folder at `path`, in a folder that is there, and returns whether it was missing.
///
/// # Errors
///
/// Returns the error of the operating system when it cannot be made.
fn create_if_missing(path: &Path) -> io::Result<bool> {
    match DirBuilder::new().create(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
#[path = "../tests/unit/solution_saves.rs"]
mod tests;
