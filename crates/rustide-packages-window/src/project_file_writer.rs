//! The [`ProjectFileWriter`] and [`WrittenPackageFiles`] types.

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

use gpui::{App, Subscription};
use rustide_commands::AgentPermission;
use rustide_user_interface::{FileAccess, OpenSolutionSaves, RUN_PROGRAMS, WaitingAccess, open_document};
use rustide_workspace::{PackageFileNote, PackageReferences, SolutionSaves, TextFile, TextFileError};

use crate::{packages_permission::ASK_PACKAGE_SOURCES, planned_change::PlannedChange};

/// What an agent needs while a project file is written (NUGET-067).
pub(crate) const CHANGE_NEEDS: &[&AgentPermission] = &[&RUN_PROGRAMS, &ASK_PACKAGE_SOURCES];

/// What stands for a central file that a change does not concern, which is not even read then.
const NO_CENTRAL_VERSIONS: &str = "<Project />";

/// Writes package references into a project file, and versions into the central file that it follows (NUGET-054, NUGET-057), with what whoever wants that may
/// do. It is made on the user interface thread, and used on another one because it waits for the disk.
#[derive(Debug)]
pub(crate) struct ProjectFileWriter {
    /// Which files may be used.
    access: FileAccess,
    /// What may still be done at the moment of writing.
    waiting: WaitingAccess,
    /// How files are written.
    saves: SolutionSaves,
}

/// The files that a change of packages has written, which can get their former texts back (NUGET-055).
#[derive(Debug)]
pub(crate) struct WrittenPackageFiles {
    /// The files, in the order in which they were written.
    files: Vec<ChangedFile>,
    /// How files are written.
    saves: SolutionSaves,
}

/// A file with its text before and after a change.
#[derive(Debug)]
struct ChangedFile {
    /// The file, as the solution names it.
    path: PathBuf,
    /// Where it is.
    place: PathBuf,
    /// Its text before.
    before: String,
    /// Its text afterwards.
    after: String,
}

/// Why a file did not get its former text back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TakeBackFailure {
    /// Something else has changed it meanwhile.
    ChangedMeanwhile,
    /// It could not be written, for this reason.
    Unwritable(String),
}

impl ProjectFileWriter {
    /// Returns the writer of `plan` for whoever is behind what runs right now, with what has to be kept until it has written.
    ///
    /// # Errors
    ///
    /// Returns that one of the files is open with unsaved changes.
    pub(crate) fn now(plan: &PlannedChange, app: &mut App) -> Result<(Self, Vec<Subscription>), String> {
        plan.files().try_for_each(|file| check_saved(file, app))?;
        let (waiting, following) = WaitingAccess::follow_with(app, CHANGE_NEEDS);
        Ok((Self { access: FileAccess::now(app), waiting, saves: OpenSolutionSaves::now(app) }, following))
    }

    /// Checks that `plan` can be written, and writes nothing. Returns what else there is to know about it.
    ///
    /// # Errors
    ///
    /// Returns why not, as a sentence.
    pub(crate) fn check(&self, plan: &PlannedChange) -> Result<Vec<PackageFileNote>, String> {
        self.changed_files(plan).map(|(_, notes)| notes)
    }

    /// Writes `plan`, the central file first, when it still leads to what `notes` say. All files are written or none.
    ///
    /// # Errors
    ///
    /// Returns why nothing was written, as a sentence, with the file that could not get its former text back if there is one.
    pub(crate) fn write(self, plan: &PlannedChange, notes: &[PackageFileNote]) -> Result<WrittenPackageFiles, String> {
        let (files, notes_now) = self.changed_files(plan)?;
        if notes_now != notes {
            return Err("The versions in the files were changed meanwhile, so nothing was written.".to_owned());
        }
        let mut written = WrittenPackageFiles { files: Vec::new(), saves: self.saves };
        for file in files {
            let replaced = self.waiting.check_place(&file.place, false).and_then(|()| {
                let replaced = written.saves.replace_text(&file.place, &file.before, &file.after);
                replaced.map_err(|error| unusable(&file.path, &error))
            });
            if let Err(reason) = replaced {
                return Err(written.give_up(reason));
            }
            written.files.push(file);
        }
        Ok(written)
    }

    /// Returns the files that `plan` changes with their texts, the central file first, and what else there is to know.
    fn changed_files(&self, plan: &PlannedChange) -> Result<(Vec<ChangedFile>, Vec<PackageFileNote>), String> {
        let project = self.read(&plan.project)?;
        let references = PackageReferences::parse(&plan.project, &project.before).map_err(|error| error.to_string())?;
        let central_file = plan.central_file().map(|file| self.read(file)).transpose()?;
        let references = match &plan.central {
            Some(central) => {
                let text = central_file.as_ref().map_or(NO_CENTRAL_VERSIONS, |file| file.before.as_str());
                references.with_central_versions(&central.file, text).map_err(|error| error.to_string())?
            }
            None => references,
        };
        let changed = references.with_changes(&plan.changes).map_err(|error| error.to_string())?;
        let central = central_file.zip(changed.central_text).map(|(file, after)| ChangedFile { after, ..file });
        let project = ChangedFile { after: changed.project_text, ..project };
        let files = central.into_iter().chain([project]).filter(|file| file.before != file.after).collect();
        Ok((files, changed.notes))
    }

    /// Reads the file at `path`, whose text is the same afterwards until something changes it.
    fn read(&self, path: &Path) -> Result<ChangedFile, String> {
        let place = self.access.place_to_write(path)?;
        let file = TextFile::read_as(&place, self.saves.detection()).map_err(|error| unusable(path, &error))?;
        Ok(ChangedFile { path: path.to_path_buf(), place, after: file.text.clone(), before: file.text })
    }
}

impl WrittenPackageFiles {
    /// Returns the files that were written.
    pub(crate) fn paths(&self) -> Vec<PathBuf> {
        self.files.iter().map(|file| file.path.clone()).collect()
    }

    /// Gives each file its former text back, the last one first, unless something else has changed it since. Returns what became of each.
    pub(crate) fn take_back(&self) -> Vec<(PathBuf, Result<(), TakeBackFailure>)> {
        let take_back = |file: &ChangedFile| {
            let taken = self.saves.replace_text(&file.place, &file.after, &file.before).map_err(|error| {
                if matches!(error, TextFileError::Changed { .. }) { TakeBackFailure::ChangedMeanwhile } else { TakeBackFailure::Unwritable(error.reason()) }
            });
            (file.path.clone(), taken)
        };
        self.files.iter().rev().map(take_back).collect()
    }

    /// Gives the files their former texts back because the next one could not be written for `reason`. Returns that with the files that have the change still.
    fn give_up(&self, reason: String) -> String {
        let mut said = reason;
        for (path, taken) in self.take_back() {
            if taken.is_err() {
                // Writing into a text cannot fail.
                let _is_written: bool =
                    write!(said, " {} could not get its former text back, so a part of the change is still in it.", file_name(&path)).is_ok();
            }
        }
        said
    }
}

/// Checks that the file at `path` has no unsaved changes in an editor (NUGET-090).
///
/// # Errors
///
/// Returns that it has.
pub(crate) fn check_saved(path: &Path, app: &App) -> Result<(), String> {
    if open_document(app, path).is_some_and(|document| document.is_dirty(app)) {
        return Err(format!("{} has unsaved changes in the editor. Save or undo them first.", file_name(path)));
    }
    Ok(())
}

/// Returns why the file at `path` cannot be used, as a sentence.
pub(crate) fn unusable(path: &Path, error: &TextFileError) -> String {
    format!("{} could not be changed: {}.", file_name(path), error.reason().trim_end_matches('.'))
}

/// Returns the name of the file at `path`.
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}
