//! Closing a document and exiting without losing unsaved changes: the save prompt, as a question, and what follows its answers (EDITOR-081, EDITOR-121,
//! QUESTION-022, QUESTION-023).

use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
};

use gpui::{App, Entity};
use rustide_commands::{CommandError, CommandId, CommandOrigin};

use crate::{
    CommandDispatcher, DISCARD_UNSAVED_WORK, DocumentEntry, DocumentError, DocumentWell, EXIT_RUSTIDE, ModalDialog, Question, QuestionAnswer, QuestionItem,
    QuestionKind, QuestionService, SolutionService, StatusMessage,
    changed_files::{changed_files, save_changed_files},
    document_commands::SAVED_MESSAGE,
    exiting::exit_rustide,
    options_window::OptionsWindow,
    saving_documents::{SAVE_OVER_CHANGES, SAVE_OVER_CHANGES_BEFORE_EXIT, SavePurpose, save_documents},
};

/// The answer that saves the listed documents and goes on.
const SAVE: QuestionAnswer = QuestionAnswer { id: "save", permissions: &[], is_default: true, is_way_out: false };

/// The answer that goes on and loses the changes.
const DO_NOT_SAVE: QuestionAnswer = QuestionAnswer { id: "dont-save", permissions: &[&DISCARD_UNSAVED_WORK], is_default: false, is_way_out: false };

/// The answer that leaves everything as it is.
pub(crate) const CANCEL: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: false, is_way_out: true };

/// Whether documents are saved before they close.
const SAVE_CHANGES: QuestionKind = QuestionKind {
    id: "documents.save-changes",
    description: "Whether documents with unsaved changes are saved before they close.",
    answers: &[SAVE, DO_NOT_SAVE, CANCEL],
    user_only: None,
};

/// The identifier of the question about files that another program changed while they have unsaved edits (OUTSIDE-020, OUTSIDE-103).
pub(crate) const CHANGED_ON_DISK_KIND: &str = "documents.changed-on-disk";

/// The answer that loads the version from the disk, taking the edits out of the document (OUTSIDE-024).
pub(crate) const LOAD_FROM_DISK: QuestionAnswer = QuestionAnswer { id: "load", permissions: &[&DISCARD_UNSAVED_WORK], is_default: false, is_way_out: false };

/// The answer that keeps the document's edits (OUTSIDE-023).
const KEEP_MY_EDITS: QuestionAnswer = QuestionAnswer { id: "keep", permissions: &[], is_default: true, is_way_out: true };

/// Which version of files that another program changed is kept while they have unsaved edits (OUTSIDE-020).
const CHANGED_ON_DISK: QuestionKind = QuestionKind {
    id: CHANGED_ON_DISK_KIND,
    description: "Which version of a file is kept when another program changed it while it has unsaved edits: the one on the disk, or the edits.",
    answers: &[LOAD_FROM_DISK, KEEP_MY_EDITS],
    user_only: None,
};

/// Whether documents are saved before Rustide exits. What goes on from here exits, so for an agent that counts too (QUESTION-062).
const SAVE_CHANGES_BEFORE_EXIT: QuestionKind = QuestionKind {
    id: "documents.save-changes-before-exit",
    description: "Whether documents with unsaved changes are saved before Rustide exits.",
    answers: &[
        QuestionAnswer { permissions: &[&EXIT_RUSTIDE], ..SAVE },
        QuestionAnswer { permissions: &[&DISCARD_UNSAVED_WORK, &EXIT_RUSTIDE], ..DO_NOT_SAVE },
        CANCEL,
    ],
    user_only: None,
};

/// What the user or an agent wants to leave: a document, or Rustide.
#[derive(Debug, Clone)]
struct Leaving {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The path of the document that closes; `None` when Rustide exits.
    document: Option<PathBuf>,
    /// Who wants it, which a question that is asked again still says.
    origin: CommandOrigin,
}

/// Registers the questions about unsaved changes.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_saving_questions(app: &mut App) -> Result<(), CommandError> {
    [SAVE_CHANGES, SAVE_CHANGES_BEFORE_EXIT, CHANGED_ON_DISK, SAVE_OVER_CHANGES, SAVE_OVER_CHANGES_BEFORE_EXIT]
        .into_iter()
        .try_for_each(|kind| QuestionService::register(app, kind).map_err(|_| CommandError::DuplicateId { id: CommandId::new(kind.id) }))
}

/// Closes the document at `path` when it has no unsaved changes; otherwise asks first whether to save it.
///
/// # Errors
///
/// Returns why nothing happened: a question is open, or no document has this path.
pub(crate) fn close_or_ask(documents: &Entity<DocumentWell>, path: &Path, app: &mut App) -> Result<(), String> {
    QuestionService::check_can_ask(app).map_err(|error| error.to_string())?;
    let Some(document) = documents.read(app).find(path).map(|entry| entry.path().to_path_buf()) else {
        return Err(DocumentError::NotOpen { path: path.display().to_string() }.to_string());
    };
    let origin = CommandDispatcher::origin(app);
    Leaving { documents: documents.clone(), document: Some(document), origin }.leave_or_ask(app)
}

/// Closes the solution when its configuration and project files have no unsaved changes; otherwise asks first whether to save them, as for documents
/// (BUILDCONFIG-052, EDITOR-121).
///
/// # Errors
///
/// Returns why nothing happened: a question is open, or the origin may not open one.
pub(crate) fn close_solution_or_ask(solution: &Entity<SolutionService>, app: &mut App) -> Result<(), String> {
    let files = changed_files(app);
    if files.is_empty() {
        solution.update(app, SolutionService::close);
        return Ok(());
    }
    QuestionService::check_can_ask(app).map_err(|error| error.to_string())?;
    let origin = CommandDispatcher::origin(app);
    let question = Question {
        kind: SAVE_CHANGES.id,
        origin,
        title: "Rustide".into(),
        text: "Do you want to save the changes to these items?".into(),
        items: changed_file_items(&files),
        note: None,
        labels: vec![(SAVE.id, "Save".into()), (DO_NOT_SAVE.id, "Don't Save".into()), (CANCEL.id, "Cancel".into())],
    };
    let closing = solution.clone();
    QuestionService::ask(app, question, move |answer, answer_app| {
        if answer == DO_NOT_SAVE.id {
            closing.update(answer_app, SolutionService::close);
        } else if answer == SAVE.id {
            save_changed_files_and_close(&closing, answer_app);
        }
    })
    .map(drop)
    .map_err(|error| error.to_string())
}

/// Returns the list items of a question about `files`: each file's name, with its folder when another file has the same name.
fn changed_file_items(files: &[PathBuf]) -> Vec<QuestionItem> {
    let labels: Vec<String> =
        files.iter().map(|path| path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())).collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for label in &labels {
        *counts.entry(label.as_str()).or_default() += 1;
    }
    files
        .iter()
        .zip(&labels)
        .map(|(path, label)| {
            let item = QuestionItem::new(label.as_str()).with_path(path.clone());
            match path.parent().filter(|_| counts.get(label.as_str()).copied().unwrap_or_default() > 1) {
                Some(folder) => item.with_detail(folder.display().to_string()),
                None => item,
            }
        })
        .collect()
}

/// Writes the changed files of other features and closes the solution when all were written; otherwise the status bar says why not and the solution stays open.
/// The features start saving here, while the answer runs, so on behalf of whoever counts as giving it: a task would save as Rustide, which may write every
/// file (BUILDCONFIG-054).
fn save_changed_files_and_close(solution: &Entity<SolutionService>, app: &mut App) {
    let solution = solution.clone();
    let saving = save_changed_files(app);
    app.spawn(async move |task_app| {
        let mut failures = Vec::new();
        for task in saving {
            if let Err(error) = task.await {
                failures.push(error);
            }
        }
        task_app.update(|update_app| {
            if failures.is_empty() {
                StatusMessage::set(update_app, SAVED_MESSAGE);
                solution.update(update_app, SolutionService::close);
            } else {
                StatusMessage::set(update_app, failures.join("; "));
            }
        });
    })
    .detach();
}

/// Exits Rustide when no document has unsaved changes; otherwise asks first whether to save those that have. File > Exit and closing the main window both
/// come here. While a dialog waits for the user, nothing closes, and a user who wants to exit gets that dialog in front (OPTIONS-006).
///
/// # Errors
///
/// Returns why nothing happened: a question or the options window is open.
pub(crate) fn exit_or_ask(documents: &Entity<DocumentWell>, app: &mut App) -> Result<(), String> {
    check_can_exit(app)?;
    let origin = CommandDispatcher::origin(app);
    Leaving { documents: documents.clone(), document: None, origin }.leave_or_ask(app)
}

/// Checks that no dialog which waits for the user is in the way of exiting, or of a question before it. While one waits, nothing closes, and a user who
/// wants to exit gets that dialog in front (OPTIONS-006).
///
/// # Errors
///
/// Returns why nothing happens: a question or the options window is open.
pub(crate) fn check_can_exit(app: &mut App) -> Result<(), String> {
    let can_leave = QuestionService::check_can_ask(app).map_err(|error| error.to_string()).and_then(|()| OptionsWindow::check_closed(app));
    if can_leave.is_err() && !matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
        ModalDialog::bring_last_to_front(app);
    }
    can_leave
}

impl Leaving {
    /// Returns the documents whose unsaved changes would be lost, in tab order: the one that closes, or any when Rustide exits.
    fn unsaved(&self, app: &App) -> Vec<DocumentEntry> {
        let documents = self.documents.read(app).documents();
        let is_left = |entry: &DocumentEntry| self.document.as_ref().is_none_or(|path| entry.path() == path);
        documents.into_iter().filter(|entry| is_left(entry) && entry.is_dirty(app)).cloned().collect()
    }

    /// Checks that whoever wants to go on now could save `unsaved`. An agent cannot save what is closed to it, and what it starts must not lose the changes
    /// either, so then nothing is done at all (GITBASE-098).
    ///
    /// # Errors
    ///
    /// Returns which documents are in the way, and why.
    fn check_access(unsaved: &[DocumentEntry], app: &App) -> Result<(), String> {
        let refusals = unsaved.iter().filter_map(|entry| Some(format!("{} has unsaved changes. {}", entry.path().display(), entry.check_access(app).err()?)));
        let refused = refusals.collect::<Vec<_>>().join(" ");
        if refused.is_empty() { Ok(()) } else { Err(refused) }
    }

    /// Closes the document or exits when nothing unsaved would be lost, and asks otherwise.
    ///
    /// # Errors
    ///
    /// Returns why it could not ask, or why an agent cannot go on.
    fn leave_or_ask(self, app: &mut App) -> Result<(), String> {
        let unsaved = self.unsaved(app);
        if unsaved.is_empty() {
            self.leave(app);
            return Ok(());
        }
        Self::check_access(&unsaved, app)?;
        let kind = if self.document.is_some() { SAVE_CHANGES } else { SAVE_CHANGES_BEFORE_EXIT };
        let question = Question {
            kind: kind.id,
            origin: self.origin,
            title: "Rustide".into(),
            text: "Do you want to save the changes to these items?".into(),
            items: QuestionItem::for_documents(&unsaved, app),
            note: None,
            labels: vec![(SAVE.id, "Save".into()), (DO_NOT_SAVE.id, "Don't Save".into()), (CANCEL.id, "Cancel".into())],
        };
        let asked = paths_of(&unsaved);
        QuestionService::ask(app, question, move |answer, answer_app| self.answered(&asked, answer, answer_app)).map(drop).map_err(|error| error.to_string())
    }

    /// Carries out `answer` to the question that named the documents at `asked`. When others are unsaved by now, nothing happens and the question comes again;
    /// when none is, there is nothing left to ask (QUESTION-022).
    fn answered(self, asked: &BTreeSet<PathBuf>, answer: &str, app: &mut App) {
        if answer == CANCEL.id {
            return;
        }
        let unsaved = self.unsaved(app);
        if unsaved.is_empty() || paths_of(&unsaved) != *asked {
            self.leave_or_show_why_not(app);
        } else if let Err(message) = Self::check_access(&unsaved, app) {
            StatusMessage::set(app, message);
        } else if answer == SAVE.id {
            self.save_and_leave(unsaved, app);
        } else {
            self.leave(app);
        }
    }

    /// Saves `unsaved`, then looks again: what was changed while the files were written is asked about, and nothing closes before (QUESTION-023). When a save
    /// fails, or another program has changed a file and the answer is Cancel (OUTSIDE-041), the documents stay open, Rustide does not exit, and the status bar
    /// says why. All of it happens on behalf of whoever wanted it, or of the agent that gave the answer.
    fn save_and_leave(self, unsaved: Vec<DocumentEntry>, app: &mut App) {
        let purpose = if self.document.is_some() { SavePurpose::SAVING } else { SavePurpose::EXITING };
        let saving = save_documents(unsaved, purpose, app);
        app.spawn(async move |task_app| {
            let saved = saving.await;
            task_app.update(|saved_app| match saved {
                Ok(saved) => {
                    if saved.is_any_saved {
                        StatusMessage::set(saved_app, SAVED_MESSAGE);
                    }
                    CommandDispatcher::run_for(saved_app, saved.origin, |origin_app| self.leave_or_show_why_not(origin_app));
                }
                Err(problem) => StatusMessage::set(saved_app, problem.into_message()),
            });
        })
        .detach();
    }

    /// Does what [`Leaving::leave_or_ask`] does where no command is there to say that it could not ask; the status bar says it then.
    fn leave_or_show_why_not(self, app: &mut App) {
        if let Err(message) = self.leave_or_ask(app) {
            StatusMessage::set(app, message);
        }
    }

    /// Closes the document, or exits Rustide.
    fn leave(&self, app: &mut App) {
        let Some(path) = &self.document else {
            exit_rustide(app);
            return;
        };
        if let Err(error) = self.documents.update(app, |well, context| well.close(path, context)) {
            tracing::debug!(%error, "the document was closed already");
        }
    }
}

/// Returns the paths of `entries`.
fn paths_of(entries: &[DocumentEntry]) -> BTreeSet<PathBuf> {
    entries.iter().map(|entry| entry.path().to_path_buf()).collect()
}
