//! The [`ProjectFileQuestion`] type.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

use futures_channel::oneshot;
use gpui::{App, AppContext as _, AsyncApp};
use rustide_commands::{AgentPermission, CommandOrigin};
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, DocumentEntry, FileAccess, FileChangesError, PreparedQuestion, QuestionService, SaveProblem, SavePurpose,
    TextByReader, open_document, save_documents,
};
use rustide_workspace::ProjectFileChange;

use crate::{
    followed_place::FollowedPlace,
    project_references::{SAVE, question_about_unsaved_edits},
    reference_change::file_name,
};

/// What an agent reads in the place of a question about files that it may not use (FILEOP-217).
const OUTSIDE_QUESTION: &str = "This is a question about files outside the folders AI agents may use.";

/// The question before an operation on files changes a project file with unsaved edits (FILEOP-094).
#[derive(Debug)]
pub(crate) struct ProjectFileQuestion<'work> {
    /// Its title, which names the operation.
    pub(crate) title: &'static str,
    /// The files and folders that the operation is about. Whoever answers has to be allowed to use them too.
    pub(crate) paths: Vec<PathBuf>,
    /// What an agent needs for the operation.
    pub(crate) needs: &'static [&'static AgentPermission],
    /// Whether nobody wants the operation any more.
    pub(crate) stop: &'work AtomicBool,
}

/// Why nothing was done with the files and folders of an operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ItemProblem {
    /// Nobody wanted it any more.
    Stopped,
    /// Something is in the way.
    Refused {
        /// The sentence that says what.
        message: String,
        /// The file that it names beside the items, if there is one.
        file: Option<PathBuf>,
    },
}

impl ProjectFileQuestion<'_> {
    /// Asks whether the unsaved edits of `document`, a project file that the operation changes, are saved, and saves them. Returns who is behind the operation
    /// from then on, which is whoever answered.
    ///
    /// # Errors
    ///
    /// Returns that somebody has cancelled it, or why the file was not saved.
    pub(crate) async fn save_first(&self, document: DocumentEntry, origin: CommandOrigin, app: &mut AsyncApp) -> Result<CommandOrigin, ItemProblem> {
        let (needs, project_file) = (self.needs, document.path().to_path_buf());
        let paths: Vec<PathBuf> = self.paths.iter().cloned().chain([project_file.clone()]).collect();
        let places = app.background_spawn(async move { FollowedPlace::follow_all(paths) }).await;
        if self.stop.load(Ordering::Relaxed) {
            return Err(ItemProblem::Stopped);
        }
        let checked = places.clone();
        let (sender, reply) = oneshot::channel();
        let ask = |ask_app: &mut App| {
            // Whoever may not use the project file is not asked, and hears nothing about its edits (FILEOP-212).
            check_may_go_on(&checked, needs, ask_app)?;
            let question = question_about_unsaved_edits(self.title, &file_name(&project_file), CommandDispatcher::origin(ask_app));
            let tell = move |answer: &'static str, answer_app: &mut App| {
                if sender.send((answer, CommandDispatcher::origin(answer_app))).is_err() {
                    tracing::debug!("nobody waited for the answer about a project file with unsaved edits");
                }
            };
            let check = move |_: &'static str, check_app: &mut App| check_may_go_on(&checked, needs, check_app);
            ask_about_files(PreparedQuestion::new(question, tell).with_check(check), vec![project_file], ask_app)
        };
        app.update(|ask_app| CommandDispatcher::run_for(ask_app, origin, ask)).map_err(ItemProblem::refused)?;
        let Ok((answer, answerer)) = reply.await else { return Err(ItemProblem::Stopped) };
        if answer != SAVE.id || self.stop.load(Ordering::Relaxed) {
            return Err(ItemProblem::Stopped);
        }
        let purpose = SavePurpose::before(move |check_app| check_may_go_on(&places, needs, check_app));
        let saving = app.update(|save_app| CommandDispatcher::run_for(save_app, answerer, |origin_app| save_documents(vec![document], purpose, origin_app)));
        saving.await.map(|saved| saved.origin).map_err(|problem| ItemProblem::refused(SaveProblem::into_message(problem)))
    }
}

impl ItemProblem {
    /// Returns the problem that `message` tells, which names no other file.
    pub(crate) const fn refused(message: String) -> Self {
        Self::Refused { message, file: None }
    }

    /// Returns the problem `error`, for which nothing was done, told as `message`.
    pub(crate) fn of(error: &FileChangesError, message: String) -> Self {
        let named = if let FileChangesError::NotPutBack { cause, .. } = error { cause } else { error };
        let file = if let FileChangesError::File { path, .. } | FileChangesError::Outdated { path } = named { Some(path.clone()) } else { None };
        Self::Refused { message, file }
    }
}

/// Returns the open document of the first project file of `changes` that has unsaved edits.
pub(crate) fn unsaved_project_file(changes: &[ProjectFileChange], app: &App) -> Option<DocumentEntry> {
    changes.iter().filter_map(|change| open_document(app, change.path())).find(|document| document.is_dirty(app))
}

/// Asks `prepared`, whose text and note can name the files and folders at `named`. An agent that may not use all of them only reads that there is a question
/// about such files (FILEOP-217).
///
/// # Errors
///
/// Returns why nobody was asked.
pub(crate) fn ask_about_files(prepared: PreparedQuestion, named: Vec<PathBuf>, app: &mut App) -> Result<(), String> {
    let text = TextByReader::new(prepared.text()).or_without(named, OUTSIDE_QUESTION);
    QuestionService::ask_prepared(app, prepared.with_text_by_reader(text)).map(drop).map_err(|error| error.to_string())
}

/// Checks that whoever is responsible now has the permissions `needs` and may use the files and folders `places`, by their names and where these lead.
///
/// # Errors
///
/// Returns why not.
pub(crate) fn check_may_go_on(places: &[FollowedPlace], needs: &[&'static AgentPermission], app: &App) -> Result<(), String> {
    let access = FileAccess::now(app);
    places.iter().try_for_each(|place| access.check(place.path(), Some(place.destination())))?;
    AgentPermissions::check_going_on(app, needs)
}
