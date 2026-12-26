//! Writing projects into a solution file on a background thread: [`write_projects`] and [`read_written`].

use std::path::Path;

use rustide_user_interface::{FileAccess, WaitingAccess};
use rustide_workspace::{AddedProject, SolutionFile, SolutionSaves, TextFile, TextFileError};

use crate::error::AdditionProblem;

/// How often the solution file is read again when another program changes it while the projects are written into it (OUTSIDE-076).
const MOST_ATTEMPTS: usize = 5;

/// Writes `projects` into the solution file at `solution` as `saves` do it. What another program writes into the file meanwhile stays: then the projects are
/// added to that (FILEOP-095). `access` says what may still be done at that moment: the user can have switched something off, or closed a folder, since the
/// work was handed over (NEWPROJ-069).
///
/// # Errors
///
/// Returns why that is not possible. The file is as it was then.
pub(crate) fn write_projects(solution: &Path, projects: &[AddedProject], access: &WaitingAccess, saves: &SolutionSaves) -> Result<(), AdditionProblem> {
    // The place that was checked is written, and not its name, which could lead elsewhere by now.
    let place = access.place_to_write(solution).map_err(AdditionProblem::Failed)?;
    check_places(solution, projects, &access.files())?;
    let mut attempts = 1..=MOST_ATTEMPTS;
    loop {
        attempts.next();
        let before = TextFile::read_as(&place, saves.detection()).map_err(|error| not_changed(solution, projects, &error))?.text;
        let mut edited = before.clone();
        for project in projects {
            edited = project.add_to(solution, &edited)?;
        }
        access.check_place(&place, false).map_err(AdditionProblem::Failed)?;
        match saves.replace_text(&place, &before, &edited) {
            Ok(()) => return Ok(()),
            Err(TextFileError::Changed { .. }) if !attempts.is_empty() => {}
            Err(error) => return Err(not_changed(solution, projects, &error)),
        }
    }
}

/// Returns the solution that has just been written to `solution`.
///
/// # Errors
///
/// Returns that it cannot be read. It has the projects all the same.
pub(crate) fn read_written(solution: &Path) -> Result<SolutionFile, String> {
    SolutionFile::read(solution).map_err(|error| format!("The solution file was changed, but cannot be read any more: {error}"))
}

/// Checks where the names of `projects` and of `solution` lead now.
///
/// # Errors
///
/// Returns why one of them may not be used.
pub(crate) fn check_places(solution: &Path, projects: &[AddedProject], access: &FileAccess) -> Result<(), AdditionProblem> {
    let mut places = projects.iter().map(|project| project.path.as_path()).chain([solution]);
    places.try_for_each(|place| access.check_on_disk(place)).map_err(AdditionProblem::Failed)
}

/// Returns that the solution file at `solution` could not be changed for `projects` because of `error`.
pub(crate) fn not_changed(solution: &Path, projects: &[AddedProject], error: &TextFileError) -> AdditionProblem {
    let names: Vec<String> = projects.iter().map(|project| name_of(&project.path)).collect();
    AdditionProblem::Failed(format!("{} was not added, because {} could not be changed: {}", names.join(", "), solution.display(), error.reason()))
}

/// Returns the name of the project file at `path`.
pub(crate) fn name_of(path: &Path) -> String {
    path.file_stem().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

#[cfg(test)]
#[path = "../tests/unit/solution_writing.rs"]
mod tests;
