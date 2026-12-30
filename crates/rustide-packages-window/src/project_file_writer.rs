//! The [`ProjectFileWriter`] and [`WrittenPackageFiles`] types.

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

use gpui::{App, Subscription};
use rustide_commands::AgentPermission;
use rustide_host_protocol::PackageChange;
use rustide_platform::{PathSet, is_same_path};
use rustide_user_interface::{FileAccess, OpenSolutionSaves, RUN_PROGRAMS, WaitingAccess, main_document_well};
use rustide_workspace::{PackageFileNote, PackageReferences, SolutionSaves, TextFile, TextFileError};

use crate::{
    packages_permission::ASK_PACKAGE_SOURCES,
    planned_change::PlannedChange,
    planned_changes::{PlannedChanges, is_same_name},
};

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
    /// The names and versions of the packages that a project before has brought to it.
    brought: Vec<(String, String)>,
}

impl ChangedFile {
    /// Returns whether `note` only repeats that a version is there, which another project of the same change has brought.
    fn is_known(&self, note: &PackageFileNote) -> bool {
        let (package, version) = match note {
            PackageFileNote::CentralVersionChanged { package, version, .. } | PackageFileNote::CentralVersionKept { package, version, .. } => {
                (package, version)
            }
            PackageFileNote::RangeReplaced { .. } => return false,
        };
        self.brought.iter().any(|(known, brought)| is_same_name(known, package) && brought == version)
    }
}

/// The files with unsaved changes in an editor at one moment (NUGET-090). They are few, however many files somebody asks about.
#[derive(Debug)]
pub(crate) struct UnsavedFiles(PathSet);

impl UnsavedFiles {
    /// Returns the files that have unsaved changes now.
    pub(crate) fn now(app: &App) -> Self {
        let Some(documents) = main_document_well(app) else { return Self(PathSet::default()) };
        let open = documents.read(app).documents().into_iter();
        Self(open.filter(|document| document.is_dirty(app)).map(|document| document.path().to_path_buf()).collect())
    }

    /// Returns whether there are none.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Checks that the file at `path` has no unsaved changes.
    ///
    /// # Errors
    ///
    /// Returns that it has.
    pub(crate) fn check(&self, path: &Path) -> Result<(), String> {
        if !self.is_empty() && self.0.contains(path) {
            return Err(format!("{} has unsaved changes in the editor. Save or undo them first.", file_name(path)));
        }
        Ok(())
    }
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
    pub(crate) fn now(plan: &PlannedChanges, app: &mut App) -> Result<(Self, Vec<Subscription>), String> {
        let unsaved = UnsavedFiles::now(app);
        if !unsaved.is_empty() {
            plan.files().into_iter().try_for_each(|file| unsaved.check(file))?;
        }
        let (waiting, following) = WaitingAccess::follow_with(app, CHANGE_NEEDS);
        Ok((Self { access: FileAccess::now(app), waiting, saves: OpenSolutionSaves::now(app) }, following))
    }

    /// Checks that `plan` can be written, and writes nothing. Returns what else there is to know about each of its parts.
    ///
    /// # Errors
    ///
    /// Returns why not, as a sentence.
    pub(crate) fn check(&self, plan: &PlannedChanges) -> Result<Vec<Vec<PackageFileNote>>, String> {
        self.changed_files(plan).map(|(_, notes)| notes)
    }

    /// Writes `plan`, the central files first, when it still leads to what `notes` say. All files are written or none.
    ///
    /// # Errors
    ///
    /// Returns why nothing was written, as a sentence, with the file that could not get its former text back if there is one.
    pub(crate) fn write(self, plan: &PlannedChanges, notes: &[Vec<PackageFileNote>]) -> Result<WrittenPackageFiles, String> {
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

    /// Returns the files that `plan` changes with their texts, the central files first, and what else there is to know about each part.
    ///
    /// Each part finds a central file as the parts before have left it, so that several projects change it once. A new version there counts for all of them,
    /// so the projects that bring one come first.
    fn changed_files(&self, plan: &PlannedChanges) -> Result<(Vec<ChangedFile>, Vec<Vec<PackageFileNote>>), String> {
        let is_updating = |part: &PlannedChange| part.changes.iter().any(|change| matches!(change, PackageChange::Update { .. }));
        let mut order: Vec<(usize, &PlannedChange)> = plan.parts().iter().enumerate().collect();
        order.sort_by_key(|(_, part)| !is_updating(part));
        let (mut central_files, mut project_files, mut notes) = (Vec::new(), Vec::new(), Vec::new());
        for (place, part) in order {
            let central_place = part.central_file().map(|file| self.place_among(&mut central_files, file)).transpose()?;
            let central = central_place.and_then(|found| central_files.get_mut(found));
            let (project, part_notes) = self.change_part(part, central)?;
            project_files.push((place, project));
            notes.push((place, part_notes));
        }
        notes.sort_by_key(|(place, _)| *place);
        project_files.sort_by_key(|(place, _)| *place);
        let files = central_files.into_iter().chain(project_files.into_iter().map(|(_, file)| file)).filter(|file| file.before != file.after).collect();
        Ok((files, notes.into_iter().map(|(_, part_notes)| part_notes).collect()))
    }

    /// Returns the place of the central file at `file` among `known`, where it is read to when it is not there yet.
    fn place_among(&self, known: &mut Vec<ChangedFile>, file: &Path) -> Result<usize, String> {
        if let Some(place) = known.iter().position(|other| is_same_path(&other.path, file)) {
            return Ok(place);
        }
        known.push(self.read(file)?);
        Ok(known.len().saturating_sub(1))
    }

    /// Returns the project file of `part` as it is changed, and what else there is to know, and changes the text of its `central` file.
    fn change_part(&self, part: &PlannedChange, central: Option<&mut ChangedFile>) -> Result<(ChangedFile, Vec<PackageFileNote>), String> {
        let project = self.read(&part.project)?;
        let references = PackageReferences::parse(&part.project, &project.before).map_err(|error| error.to_string())?;
        let references = match &part.central {
            Some(versions) => {
                let text = central.as_ref().map_or(NO_CENTRAL_VERSIONS, |file| file.after.as_str());
                references.with_central_versions(&versions.file, text).map_err(|error| error.to_string())?
            }
            None => references,
        };
        let mut changed = references.with_changes(&part.changes).map_err(|error| error.to_string())?;
        if let Some(file) = central {
            changed.notes.retain(|note| !file.is_known(note));
            if let Some(after) = changed.central_text {
                file.after = after;
            }
            file.brought.extend(changed.notes.iter().filter_map(brought_version));
        }
        Ok((ChangedFile { after: changed.project_text, ..project }, changed.notes))
    }

    /// Reads the file at `path`, whose text is the same afterwards until something changes it.
    fn read(&self, path: &Path) -> Result<ChangedFile, String> {
        let place = self.access.place_to_write(path)?;
        let file = TextFile::read_as(&place, self.saves.detection()).map_err(|error| unusable(path, &error))?;
        Ok(ChangedFile { path: path.to_path_buf(), place, after: file.text.clone(), before: file.text, brought: Vec::new() })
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

/// Returns the package and its version when `note` says that a central file gets that.
fn brought_version(note: &PackageFileNote) -> Option<(String, String)> {
    match note {
        PackageFileNote::CentralVersionChanged { package, version, .. } => Some((package.clone(), version.clone())),
        PackageFileNote::CentralVersionKept { .. } | PackageFileNote::RangeReplaced { .. } => None,
    }
}

/// Returns why the file at `path` cannot be used, as a sentence.
pub(crate) fn unusable(path: &Path, error: &TextFileError) -> String {
    format!("{} could not be changed: {}.", file_name(path), error.reason().trim_end_matches('.'))
}

/// Returns the name of the file at `path`.
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}
