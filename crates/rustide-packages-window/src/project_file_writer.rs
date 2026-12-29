//! The [`ProjectFileWriter`] and [`WrittenProjectFile`] types.

use std::path::{Path, PathBuf};

use gpui::{App, Subscription};
use rustide_commands::AgentPermission;
use rustide_host_protocol::PackageChange;
use rustide_user_interface::{FileAccess, OpenSolutionSaves, RUN_PROGRAMS, WaitingAccess, open_document};
use rustide_workspace::{PackageReferences, SolutionSaves, TextFile, TextFileError};

use crate::packages_permission::ASK_PACKAGE_SOURCES;

/// What an agent needs while a project file is written (NUGET-067).
pub(crate) const CHANGE_NEEDS: &[&AgentPermission] = &[&RUN_PROGRAMS, &ASK_PACKAGE_SOURCES];

/// Writes package references into a project file (NUGET-054), with what whoever wants that may do. It is made on the user interface thread, and used on another
/// one because it waits for the disk.
#[derive(Debug)]
pub(crate) struct ProjectFileWriter {
    /// Which files may be used.
    access: FileAccess,
    /// What may still be done at the moment of writing.
    waiting: WaitingAccess,
    /// How files are written.
    saves: SolutionSaves,
}

/// A project file that was written, and can get its former text back (NUGET-055).
#[derive(Debug)]
pub(crate) struct WrittenProjectFile {
    /// Where it is.
    place: PathBuf,
    /// Its text before.
    before: String,
    /// Its text now.
    after: String,
    /// How files are written.
    saves: SolutionSaves,
}

/// Why a project file did not get its former text back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TakeBackFailure {
    /// Something else has changed it meanwhile.
    ChangedMeanwhile,
    /// It could not be written, for this reason.
    Unwritable(String),
}

impl ProjectFileWriter {
    /// Returns the writer for whoever is behind what runs right now, with what has to be kept until it has written.
    ///
    /// # Errors
    ///
    /// Returns that the file at `project` is open with unsaved changes.
    pub(crate) fn now(project: &Path, app: &mut App) -> Result<(Self, Vec<Subscription>), String> {
        check_saved(project, app)?;
        let (waiting, following) = WaitingAccess::follow_with(app, CHANGE_NEEDS);
        Ok((Self { access: FileAccess::now(app), waiting, saves: OpenSolutionSaves::now(app) }, following))
    }

    /// Checks that `changes` can be made in the file at `project`, and writes nothing.
    ///
    /// # Errors
    ///
    /// Returns why not, as a sentence.
    pub(crate) fn check(&self, project: &Path, changes: &[PackageChange]) -> Result<(), String> {
        self.changed_texts(project, changes).map(drop)
    }

    /// Makes `changes` in the file at `project`. It is written in one piece or not at all.
    ///
    /// # Errors
    ///
    /// Returns why it was not written, as a sentence.
    pub(crate) fn write(self, project: &Path, changes: &[PackageChange]) -> Result<WrittenProjectFile, String> {
        let (place, before, after) = self.changed_texts(project, changes)?;
        self.waiting.check_place(&place, false)?;
        self.saves.replace_text(&place, &before, &after).map_err(|error| unusable(project, &error))?;
        Ok(WrittenProjectFile { place, before, after, saves: self.saves })
    }

    /// Returns where the file at `project` is, its text, and that text with `changes`.
    fn changed_texts(&self, project: &Path, changes: &[PackageChange]) -> Result<(PathBuf, String, String), String> {
        let place = self.access.place_to_write(project)?;
        let file = TextFile::read_as(&place, self.saves.detection()).map_err(|error| unusable(project, &error))?;
        let references = PackageReferences::parse(project, &file.text).map_err(|error| error.to_string())?;
        let after = references.with_changes(changes).map_err(|error| error.to_string())?;
        Ok((place, file.text, after))
    }
}

impl WrittenProjectFile {
    /// Gives the file its former text back, unless something else has changed it since.
    ///
    /// # Errors
    ///
    /// Returns why it stays as it is.
    pub(crate) fn take_back(&self) -> Result<(), TakeBackFailure> {
        self.saves.replace_text(&self.place, &self.after, &self.before).map_err(|error| {
            if matches!(error, TextFileError::Changed { .. }) { TakeBackFailure::ChangedMeanwhile } else { TakeBackFailure::Unwritable(error.reason()) }
        })
    }
}

/// Checks that the file at `project` has no unsaved changes in an editor (NUGET-090).
///
/// # Errors
///
/// Returns that it has.
pub(crate) fn check_saved(project: &Path, app: &App) -> Result<(), String> {
    if open_document(app, project).is_some_and(|document| document.is_dirty(app)) {
        return Err(format!("{} has unsaved changes in the editor. Save or undo them first.", file_name(project)));
    }
    Ok(())
}

/// Returns why the file at `project` cannot be used, as a sentence.
pub(crate) fn unusable(project: &Path, error: &TextFileError) -> String {
    format!("{} could not be changed: {}.", file_name(project), error.reason().trim_end_matches('.'))
}

/// Returns the name of the file at `project`.
fn file_name(project: &Path) -> String {
    project.file_name().unwrap_or_default().to_string_lossy().into_owned()
}
