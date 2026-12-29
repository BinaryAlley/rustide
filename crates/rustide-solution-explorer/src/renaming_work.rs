//! The [`RenamingWork`] type.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use futures_channel::oneshot;
use gpui::{App, AppContext as _, AsyncApp, Entity};
use rustide_commands::CommandOrigin;
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, DocumentEntry, FileAccess, FileChangesError, FileRenameError, QuestionService, RENAME_AND_MOVE_FILES, SaveProblem,
    SavePurpose, SolutionService, SystemEncoding, open_document, rename_items, save_documents,
};
use rustide_workspace::RenamePlan;

use crate::{
    item_renaming::link_text,
    project_references::{SAVE, question_about_unsaved_edits},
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

/// Why an item was not renamed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RenamingProblem {
    /// Nobody wanted it any more.
    Stopped,
    /// Something is in the way.
    Refused {
        /// The sentence that says what.
        message: String,
        /// The file that it names beside the item, if there is one.
        file: Option<PathBuf>,
    },
}

impl RenamingWork {
    /// Renames the item.
    ///
    /// # Errors
    ///
    /// Returns why it has its old name still.
    pub(crate) async fn run(&self, app: &mut AsyncApp) -> Result<(), RenamingProblem> {
        let mut origin = self.origin;
        let mut further_plan_count = 0;
        loop {
            let plan = self.plan(app).await?;
            if self.stop.load(Ordering::Relaxed) {
                return Err(RenamingProblem::Stopped);
            }
            if let Some(document) = app.update(|find_app| unsaved_project_file(&plan, find_app)) {
                origin = self.save_first(document, origin, app).await?;
                continue;
            }
            let stop = Arc::clone(&self.stop);
            let renaming = app.update(|rename_app| CommandDispatcher::run_for(rename_app, origin, |origin_app| rename_items(origin_app, plan, stop)));
            match renaming.await {
                Err(FileChangesError::Outdated { .. }) if further_plan_count < MOST_FURTHER_PLANS => further_plan_count += 1,
                Err(FileChangesError::GivenUp) => return Err(RenamingProblem::Stopped),
                outcome => return outcome.map_err(|error| self.problem_of(&error)),
            }
        }
    }

    /// Works out what the rename changes in the solution as it is now.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be made.
    async fn plan(&self, app: &mut AsyncApp) -> Result<RenamePlan, RenamingProblem> {
        let (known, detection) = app.update(|read_app| (self.solution.read(read_app).session().cloned(), SystemEncoding::detection(read_app)));
        let session = known.ok_or_else(|| refused("No solution is open.".to_owned()))?;
        let (old_path, new_name, is_folder) = (self.old_path.clone(), file_name(&self.new_path), self.is_folder);
        let planning = app.background_spawn(async move { RenamePlan::new(&session, &old_path, &new_name, is_folder, detection) });
        planning.await.map_err(|error| RenamingProblem::Refused { message: error.to_string(), file: Some(error.path().to_path_buf()) })
    }

    /// Asks whether the unsaved edits of `document`, a project file that the rename changes, are saved, and saves them. Returns who is behind the rename from
    /// then on, which is whoever answered (FILEOP-094).
    ///
    /// # Errors
    ///
    /// Returns that somebody has cancelled it, or why the file was not saved.
    async fn save_first(&self, document: DocumentEntry, origin: CommandOrigin, app: &mut AsyncApp) -> Result<CommandOrigin, RenamingProblem> {
        let paths = [self.old_path.clone(), self.new_path.clone(), document.path().to_path_buf()];
        let (sender, reply) = oneshot::channel();
        let asked = app.update(|ask_app| CommandDispatcher::run_for(ask_app, origin, |origin_app| ask_to_save(paths.clone(), sender, origin_app)));
        asked.map_err(refused)?;
        let Ok((answer, answerer)) = reply.await else { return Err(RenamingProblem::Stopped) };
        if answer != SAVE.id || self.stop.load(Ordering::Relaxed) {
            return Err(RenamingProblem::Stopped);
        }
        let purpose = SavePurpose::before(move |check_app| check_may_go_on(&paths, check_app));
        let saving = app.update(|save_app| CommandDispatcher::run_for(save_app, answerer, |origin_app| save_documents(vec![document], purpose, origin_app)));
        saving.await.map(|saved| saved.origin).map_err(|problem| refused(SaveProblem::into_message(problem)))
    }

    /// Returns `error`, for which nothing was renamed, as it is told.
    fn problem_of(&self, error: &FileChangesError) -> RenamingProblem {
        let named = if let FileChangesError::NotPutBack { cause, .. } = error { cause } else { error };
        let file = if let FileChangesError::File { path, .. } | FileChangesError::Outdated { path } = named { Some(path.clone()) } else { None };
        RenamingProblem::Refused { message: message_of(&file_name(&self.old_path), error), file }
    }
}

/// Asks whoever is responsible now whether the project file, the last one of `paths`, is saved before the item at the others is renamed, and tells `sender` the
/// answer and who gave it.
///
/// # Errors
///
/// Returns why nobody was asked. Whoever may not use the project file is not, and hears nothing about its edits (FILEOP-212).
fn ask_to_save(paths: [PathBuf; 3], sender: oneshot::Sender<(&'static str, CommandOrigin)>, app: &mut App) -> Result<(), String> {
    check_may_go_on(&paths, app)?;
    let [_, _, project_file] = &paths;
    let question = question_about_unsaved_edits("Rename", &file_name(project_file), CommandDispatcher::origin(app));
    let tell = move |answer: &'static str, answer_app: &mut App| {
        if sender.send((answer, CommandDispatcher::origin(answer_app))).is_err() {
            tracing::debug!("nobody waited for the answer about a project file with unsaved edits");
        }
    };
    QuestionService::ask_with_check(app, question, move |_, check_app| check_may_go_on(&paths, check_app), tell).map(drop).map_err(|error| error.to_string())
}

/// Returns the open document of the first project file that `plan` changes and that has unsaved edits.
fn unsaved_project_file(plan: &RenamePlan, app: &App) -> Option<DocumentEntry> {
    plan.project_files().iter().filter_map(|change| open_document(app, change.path())).find(|document| document.is_dirty(app))
}

/// Checks that whoever is responsible now may rename and use the files and folders at `paths`.
///
/// # Errors
///
/// Returns why not.
fn check_may_go_on(paths: &[PathBuf], app: &App) -> Result<(), String> {
    let access = FileAccess::now(app);
    paths.iter().try_for_each(|path| access.check(path, None))?;
    AgentPermissions::check_going_on(app, &[&RENAME_AND_MOVE_FILES])
}

/// Returns the problem that `message` tells, which names no other file.
const fn refused(message: String) -> RenamingProblem {
    RenamingProblem::Refused { message, file: None }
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
