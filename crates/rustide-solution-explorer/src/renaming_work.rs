//! The [`RenamingWork`] type.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gpui::{AppContext as _, AsyncApp, Entity};
use rustide_commands::CommandOrigin;
use rustide_user_interface::{CommandDispatcher, FileChangesError, FileRenameError, RENAME_AND_MOVE_FILES, SolutionService, SystemEncoding, rename_items};
use rustide_workspace::RenamePlan;

use crate::{
    item_renaming::link_text,
    project_file_question::{ItemProblem, ProjectFileQuestion, unsaved_project_file},
    reference_change::file_name,
};

/// How often a rename is worked out again when another program changes a project file in between, before Rustide gives up.
const MOST_FURTHER_PLANS: usize = 3;

/// The rename of a file or folder of a project, from the reading of the project files to its end.
///
/// The entries of the project files that name the item follow (FILEOP-091). When one of these files has unsaved edits, somebody is asked first (FILEOP-094).
/// When one changes on the disk before it is written, the rename is worked out again from what is there then (FILEOP-095).
#[derive(Debug)]
pub(crate) struct RenamingWork {
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The path that the item has.
    pub(crate) old_path: PathBuf,
    /// The path that it gets.
    pub(crate) new_path: PathBuf,
    /// Whether it is a folder.
    pub(crate) is_folder: bool,
    /// Whether nobody wants it any more.
    pub(crate) stop: Arc<AtomicBool>,
    /// Who wants it.
    pub(crate) origin: CommandOrigin,
}

impl RenamingWork {
    /// Renames the item.
    ///
    /// # Errors
    ///
    /// Returns why it has its old name still.
    pub(crate) async fn run(&self, app: &mut AsyncApp) -> Result<(), ItemProblem> {
        let paths = vec![self.old_path.clone(), self.new_path.clone()];
        let question = ProjectFileQuestion { title: "Rename", paths, needs: &[&RENAME_AND_MOVE_FILES], stop: &self.stop };
        let mut origin = self.origin;
        let mut further_plan_count = 0;
        loop {
            let plan = self.plan(app).await?;
            if self.stop.load(Ordering::Relaxed) {
                return Err(ItemProblem::Stopped);
            }
            if let Some(document) = app.update(|find_app| unsaved_project_file(plan.project_files(), find_app)) {
                origin = question.save_first(document, origin, app).await?;
                continue;
            }
            let stop = Arc::clone(&self.stop);
            let renaming = app.update(|rename_app| CommandDispatcher::run_for(rename_app, origin, |origin_app| rename_items(origin_app, plan, stop)));
            match renaming.await {
                Err(FileChangesError::Outdated { .. }) if further_plan_count < MOST_FURTHER_PLANS => further_plan_count += 1,
                Err(FileChangesError::GivenUp) => return Err(ItemProblem::Stopped),
                outcome => return outcome.map_err(|error| self.problem_of(&error)),
            }
        }
    }

    /// Works out what the rename changes in the solution as it is now.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be made.
    async fn plan(&self, app: &mut AsyncApp) -> Result<RenamePlan, ItemProblem> {
        let (known, detection) = app.update(|read_app| (self.solution.read(read_app).session().cloned(), SystemEncoding::detection(read_app)));
        let session = known.ok_or_else(|| ItemProblem::refused("No solution is open.".to_owned()))?;
        let (old_path, new_name, is_folder) = (self.old_path.clone(), file_name(&self.new_path), self.is_folder);
        let planning = app.background_spawn(async move { RenamePlan::new(&session, &old_path, &new_name, is_folder, detection) });
        planning.await.map_err(|error| ItemProblem::Refused { message: error.to_string(), file: Some(error.path().to_path_buf()) })
    }

    /// Returns `error`, for which nothing was renamed, as it is told.
    fn problem_of(&self, error: &FileChangesError) -> ItemProblem {
        ItemProblem::of(error, message_of(&file_name(&self.old_path), error))
    }
}

/// Returns what is said when the item `name` was not renamed because of `error` (FILEOP-074, FILEOP-180).
fn message_of(name: &str, error: &FileChangesError) -> String {
    match error {
        FileChangesError::Refused { refusal } => refusal.clone(),
        FileChangesError::Rename(FileRenameError::AlreadyExists { path }) => format!("{} already exists here.", file_name(path)),
        FileChangesError::Rename(FileRenameError::Name { error: reason, .. }) => reason.to_string(),
        FileChangesError::Rename(FileRenameError::Link { path }) => link_text(&file_name(path)),
        FileChangesError::Rename(FileRenameError::Failed { path, reason }) => format!("{} could not be renamed: {reason}.", file_name(path)),
        FileChangesError::Rename(FileRenameError::Document { path, reason }) => {
            format!("{name} could not be renamed, because {} {reason}.", file_name(path))
        }
        FileChangesError::NotPutBack { cause, left } => {
            let kept = left.iter().map(|file| format!(" {} {}.", file_name(&file.path), file.reason.trim_end_matches('.')));
            kept.fold(message_of(name, cause), |text, sentence| text + &sentence)
        }
        FileChangesError::Unusable(_)
        | FileChangesError::TooManyToOpen { .. }
        | FileChangesError::File { .. }
        | FileChangesError::Outdated { .. }
        | FileChangesError::Rename(_)
        | FileChangesError::NoDocumentWell
        | FileChangesError::GivenUp => format!("{name} could not be renamed: {error}."),
    }
}

#[cfg(test)]
#[path = "../tests/unit/renaming_work.rs"]
mod tests;
