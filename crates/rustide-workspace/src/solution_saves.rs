//! The [`SolutionSaves`] type.

use std::{fs, io, path::Path, slice};

use rustide_platform::{
    CheckedSave, ExpectedFile, PathDestination, SavesFolder, replace_whole_file, write_whole_file, write_whole_file_if_allowed, write_whole_file_through,
};
use rustide_text::{ByteOffset, EncodingDetection, TextEdit, TextEncoding};

use crate::{
    AgentChange, AgentWriting, EvaluationGate, FileChange, FileFingerprint, KnownText, TextFile, TextFileError,
    hidden_folder::{hidden_folder_in, prepare_hidden_folder},
};

/// The name of the folder for the temporary files of saves in the hidden folder of a solution (SOLSTATE-010).
const SAVES_FOLDER_NAME: &str = "saves";

/// What became of a file that [`SolutionSaves::save`] was asked to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileSave {
    /// The file holds the text now, with this fingerprint.
    Saved(FileFingerprint),
    /// The file is as it was, because another program has changed it: it holds something else, with this fingerprint.
    Changed(FileFingerprint),
}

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
    /// Where every file is noted that is written, when an agent decides what is in it (MCPOPTIONS-061).
    noting_gate: Option<EvaluationGate>,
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

    /// Returns the same saves for files whose content an agent decides: `gate` notes each of them right before it is written, under its own name as well as the
    /// one it is given (MCPOPTIONS-061).
    #[must_use]
    pub fn for_an_agent(self, gate: EvaluationGate) -> Self {
        Self { noting_gate: Some(gate), ..self }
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
        self.write_content(path, &encoded(path, text, encoding)?)
    }

    /// Writes `text` to the file at `path` in `encoding`, as [`Self::write`] does it, unless another program has changed the file: it is written only while it
    /// holds one of the contents with the fingerprints `known` (OUTSIDE-040, OUTSIDE-042). A file that holds what would be written already is left alone and
    /// counts as saved (OUTSIDE-025). One that is gone is written again, with its folders (OUTSIDE-031).
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Unreadable`] when nobody can say what is there, such as when it is a folder or another program holds the file, and what
    /// [`Self::write`] returns. Then it is as it was.
    pub fn save(&self, path: &Path, (text, encoding): (&str, TextEncoding), known: &[FileFingerprint]) -> Result<FileSave, TextFileError> {
        self.save_if_allowed(path, (text, encoding), known, &|_| Ok(()))
    }

    /// Does what [`Self::save`] does, and asks `check` right before the new text is put in place, or counts as saved because the file holds it already. It gets
    /// whether a file is replaced, and returns why the file may not be written any more, if so (FILECMD-052).
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Unwritable`] with the reason of `check` or because an agent's write cannot be noted (MCPOPTIONS-067), and what [`Self::save`]
    /// returns. Then the file is as it was.
    pub fn save_if_allowed(
        &self,
        path: &Path,
        (text, encoding): (&str, TextEncoding),
        known: &[FileFingerprint],
        check: &dyn Fn(bool) -> Result<(), String>,
    ) -> Result<FileSave, TextFileError> {
        let content = encoded(path, text, encoding)?;
        let refused = |reason: String| TextFileError::Unwritable { path: path.to_path_buf(), reason };
        loop {
            let present = match fs::read(path) {
                Ok(present) => Some(present),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(TextFileError::Unreadable { path: path.to_path_buf(), reason: error.to_string() }),
            };
            if let Some(bytes) = &present {
                let fingerprint = FileFingerprint::of(bytes);
                if *bytes == content {
                    return check(false).map(|()| FileSave::Saved(fingerprint)).map_err(refused);
                }
                if !known.contains(&fingerprint) {
                    return Ok(FileSave::Changed(fingerprint));
                }
            }
            let writing = self.note(path)?;
            if present.is_none() {
                path.parent().map_or(Ok(()), fs::create_dir_all).map_err(|cause| unwritable(path, &cause))?;
            }
            let expected = present.as_deref().map_or(ExpectedFile::Nothing, ExpectedFile::Holding);
            let saved = write_whole_file_if_allowed(self.folder_for(path), path, &content, expected, &|| check(present.is_some()));
            end_writing(writing);
            match saved.map_err(|error| unwritable(path, &error))? {
                CheckedSave::InPlace => return Ok(FileSave::Saved(FileFingerprint::of(&content))),
                // Another program has changed the file while the new text was on its way, so what is there now decides.
                CheckedSave::Unexpected => {}
                CheckedSave::Refused(reason) => return Err(refused(reason)),
            }
        }
    }

    /// Gives the file at `path` the content `content`, or creates it.
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Unwritable`] when the file cannot be written.
    fn write_content(&self, path: &Path, content: &[u8]) -> Result<(), TextFileError> {
        let writing = self.note(path)?;
        let written = match self.folder_for(path) {
            Some(folder) => write_whole_file_through(folder, path, content),
            None => write_whole_file(path, content),
        };
        end_writing(writing);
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
        let writing = self.note(path)?;
        let replaced = replace_whole_file(self.folder_for(path), path, (&bytes, &content));
        end_writing(writing);
        match replaced {
            Ok(true) => Ok(()),
            Ok(false) => Err(TextFileError::Changed { path: path.to_path_buf() }),
            Err(error) => Err(unwritable(path, &error)),
        }
    }

    /// Gives the file at `path` the text `edited`, as [`Self::change`] does it, provided that it holds the text `before`. When both are the same, the file is
    /// not touched.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::change`] returns.
    pub fn replace_text(&self, path: &Path, before: &str, edited: &str) -> Result<(), TextFileError> {
        if before == edited {
            return Ok(());
        }
        let edit = TextEdit::new(ByteOffset::new(0)..ByteOffset::new(before.len()), edited);
        self.change(path, &[FileChange { expected: &KnownText::of(before), edits: slice::from_ref(&edit) }])
    }

    /// Checks that the file at `path` holds the text `expected`, whichever choice about detecting UTF-8 it was read with (ENCODING-022).
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Changed`] when it holds another one, and what [`TextFile::read`] returns.
    pub fn check(&self, path: &Path, expected: &KnownText) -> Result<(), TextFileError> {
        TextFile::read_expected(path, self.detection, expected).map(drop)
    }

    /// Notes that the file at `path` is being written until the returned value is ended, when an agent decides what is in it, also for later sessions
    /// (MCPOPTIONS-067).
    ///
    /// # Errors
    ///
    /// Returns [`TextFileError::Unwritable`] when that cannot be noted. Then the file must not be written.
    fn note(&self, path: &Path) -> Result<Option<AgentWriting>, TextFileError> {
        let Some(gate) = &self.noting_gate else { return Ok(None) };
        let followed = PathDestination::of(path).path().map(Path::to_path_buf);
        let writing = gate.begin_writing(AgentChange::of_files([path.to_path_buf()].into_iter().chain(followed)));
        writing.note().map_err(|error| TextFileError::Unwritable { path: path.to_path_buf(), reason: error.to_string() })?;
        Ok(Some(writing))
    }

    /// Returns the folder for the temporary file of a save of the file at `path`, ready for that as far as possible, or `None` when it goes beside the file.
    fn folder_for(&self, path: &Path) -> Option<&SavesFolder> {
        let folder = self.folder.as_ref().filter(|folder| folder.serves(path))?;
        if let Err(error) = prepare_hidden_folder(folder.root(), Path::new(SAVES_FOLDER_NAME)) {
            // The save goes beside the file then.
            tracing::debug!(%error, folder = %folder.path().display(), "the folder for saves cannot be used");
        }
        Some(folder)
    }

    /// Names the folder for the solutions whose files are in `solution_folder`.
    pub(crate) fn in_folder(solution_folder: &Path) -> Self {
        let path = hidden_folder_in(solution_folder).join(SAVES_FOLDER_NAME);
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

/// Says that the write which [`SolutionSaves::note`] has noted is over.
fn end_writing(writing: Option<AgentWriting>) {
    if let Some(ended) = writing {
        ended.end();
    }
}

/// Returns the error for the file at `path`, which could not be written because of `error`.
fn unwritable(path: &Path, error: &io::Error) -> TextFileError {
    TextFileError::Unwritable { path: path.to_path_buf(), reason: error.to_string() }
}

#[cfg(test)]
#[path = "../tests/unit/solution_saves.rs"]
mod tests;
