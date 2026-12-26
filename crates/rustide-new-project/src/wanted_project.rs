//! The [`WantedProject`] type.

use std::path::{Path, PathBuf};

use gpui::App;
use rustide_platform::normalize_lexically;
use rustide_text::EncodingDetection;
use rustide_user_interface::{FileAccess, StatusMessage, WaitingAccess};
use rustide_workspace::{AddedProject, ProjectAdditionError, ProjectConfigurations, SolutionFile, SolutionSaves, TextFile, TextFileError};

use crate::{addition_log::AdditionResult, error::AdditionProblem};

/// How often the solution file is read again when another program changes it while the project is written into it (OUTSIDE-076).
const MOST_ATTEMPTS: usize = 5;

/// A project that somebody wants in the open solution. Its functions read and write the disk, so they belong on a background thread. Each asks the disk again
/// whether the one behind it may use the files, since a name inside an agent's folders can lead out of them (NEWPROJ-056).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WantedProject {
    /// The file of the project.
    pub path: PathBuf,
    /// The solution folder that it goes to: the names from the top, or none for the solution itself (NEWPROJ-065).
    pub solution_folder: Vec<String>,
    /// The solution file.
    pub solution: PathBuf,
}

impl WantedProject {
    /// Creates the project that `path` names, which counts from the folder of the solution file `solution` when it is not absolute, for the solution folder
    /// that `folder` names, with slashes between the names (NEWPROJ-068).
    ///
    /// # Errors
    ///
    /// Returns that the path is empty.
    pub(crate) fn new(path: &str, folder: Option<&str>, solution: &Path) -> Result<Self, String> {
        if path.trim().is_empty() {
            return Err("The path of the project file is missing.".to_owned());
        }
        let solution_folder = solution.parent().unwrap_or_else(|| Path::new(""));
        Ok(Self { path: normalize_lexically(&solution_folder.join(path.trim())), solution_folder: folder_names(folder), solution: solution.to_path_buf() })
    }

    /// Returns the name of the project.
    pub(crate) fn name(&self) -> String {
        self.path.file_stem().unwrap_or(self.path.as_os_str()).to_string_lossy().into_owned()
    }

    /// Shows `text`, which can name the project and the solution file, in the status bar. An agent that may not use one of them reads the sentence of `result`
    /// instead (NEWPROJ-073).
    pub(crate) fn tell(&self, text: String, result: AdditionResult, app: &mut App) {
        StatusMessage::set_naming_files(app, text, vec![self.path.clone(), self.solution.clone()], result.unnamed_message());
    }

    /// Checks by their names whether the project and the solution file may be used by the one that `access` is of.
    ///
    /// # Errors
    ///
    /// Returns why not, as the sentence that an agent gets.
    pub(crate) fn check_names(&self, access: &FileAccess) -> Result<(), String> {
        access.check(&self.path, None)?;
        access.check(&self.solution, None)
    }

    /// Checks where the names of the project and of the solution file lead now.
    ///
    /// # Errors
    ///
    /// Returns why one of them may not be used.
    fn check_on_disk(&self, access: &FileAccess) -> Result<(), AdditionProblem> {
        access.check_on_disk(&self.path).and_then(|()| access.check_on_disk(&self.solution)).map_err(AdditionProblem::Failed)
    }

    /// Finds out whether the project can be added to the solution file as it is on the disk now, and reads the configurations of the project. Nothing is
    /// written.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be added (NEWPROJ-051, NEWPROJ-064).
    pub(crate) fn examine(&self, access: &FileAccess, detection: EncodingDetection) -> Result<AddedProject, AdditionProblem> {
        self.check_on_disk(access)?;
        let file = self.path.file_name().unwrap_or(self.path.as_os_str()).to_string_lossy().into_owned();
        if !AddedProject::is_project_file(&self.path) {
            return Err(ProjectAdditionError::UnknownKind { file }.into());
        }
        if !self.path.is_file() {
            return Err(AdditionProblem::Refused(format!("There is no project file {file} at this place.")));
        }
        let configurations = ProjectConfigurations::read(&self.path);
        let added = AddedProject { path: self.path.clone(), solution_folder: self.solution_folder.clone(), configurations };
        let solution = TextFile::read_as(&self.solution, detection).map_err(|error| self.not_changed(&error))?;
        added.add_to(&self.solution, &solution.text)?;
        Ok(added)
    }

    /// Writes `added` into the solution file as `saves` do it, and returns the solution as it is then. What another program writes into the file meanwhile
    /// stays: then the project is added to that (FILEOP-095). `access` says what may still be done at that moment: the user can have switched something off, or
    /// closed a folder, since the work was handed over (NEWPROJ-069).
    ///
    /// # Errors
    ///
    /// Returns why that is not possible. The file is as it was then.
    pub(crate) fn write(&self, added: &AddedProject, access: &WaitingAccess, saves: &SolutionSaves) -> Result<SolutionFile, AdditionProblem> {
        // The place that was checked is written, and not its name, which could lead elsewhere by now.
        let place = access.place_to_write(&self.solution).map_err(AdditionProblem::Failed)?;
        self.check_on_disk(&access.files())?;
        let mut attempts = 1..=MOST_ATTEMPTS;
        loop {
            attempts.next();
            let before = TextFile::read_as(&place, saves.detection()).map_err(|error| self.not_changed(&error))?.text;
            let edited = added.add_to(&self.solution, &before)?;
            access.check_place(&place, false).map_err(AdditionProblem::Failed)?;
            match saves.replace_text(&place, &before, &edited) {
                Ok(()) => break,
                Err(TextFileError::Changed { .. }) if !attempts.is_empty() => {}
                Err(error) => return Err(self.not_changed(&error)),
            }
        }
        SolutionFile::read(&self.solution)
            .map_err(|error| AdditionProblem::Failed(format!("The solution file was changed, but cannot be read any more: {error}")))
    }

    /// Returns that the solution file could not be changed because of `error`.
    fn not_changed(&self, error: &TextFileError) -> AdditionProblem {
        AdditionProblem::Failed(format!("{} was not added, because {} could not be changed: {}", self.name(), self.solution.display(), error.reason()))
    }
}

/// Returns the names in `folder`, which has slashes between them.
pub(crate) fn folder_names(folder: Option<&str>) -> Vec<String> {
    folder.unwrap_or_default().split('/').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect()
}

#[cfg(test)]
#[path = "../tests/unit/wanted_project.rs"]
mod tests;
