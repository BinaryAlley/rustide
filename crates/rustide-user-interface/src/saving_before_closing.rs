//! Closing a document or the solution and exiting without losing unsaved changes: the save prompt, as a question, and what follows its answers (EDITOR-081,
//! EDITOR-121, EXITING-005, RECENTSLN-009, QUESTION-022, QUESTION-023). What a document keeps nowhere else is asked about after that (MEMPROF-100).

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
};

use gpui::{App, Entity, EntityId, Task};
use rustide_commands::{CommandError, CommandId, CommandOrigin};

use crate::{
    AgentPermissions, CommandDispatcher, DELETE_FILES, DISCARD_UNSAVED_WORK, DocumentEntry, DocumentError, DocumentWell, EXIT_RUSTIDE, ModalDialog,
    OPEN_SOLUTIONS, Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionService, SaveProblem, SavePurpose, SavedDocuments, StatusMessage,
    changed_files::{changed_files, save_changed_files, show_saved},
    closing_solution::ClosingSolution,
    document_commands::show_failed_saves,
    document_well::shown_beside,
    exiting::exit_rustide,
    options_window::OptionsWindow,
    project_loading::ChangedLoading,
    saving_documents::{SAVE_OVER_CHANGES, SAVE_OVER_CHANGES_BEFORE_CLOSING_SOLUTION, SAVE_OVER_CHANGES_BEFORE_EXIT, save_documents},
};

/// The answer that saves the listed documents and goes on.
pub(crate) const SAVE: QuestionAnswer = QuestionAnswer { id: "save", permissions: &[], is_default: true, is_way_out: false };

/// The answer that goes on and loses the changes.
const DO_NOT_SAVE: QuestionAnswer = QuestionAnswer { id: "dont-save", permissions: &[&DISCARD_UNSAVED_WORK], is_default: false, is_way_out: false };

/// The answer that leaves everything as it is.
pub(crate) const CANCEL: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: false, is_way_out: true };

/// Whether documents are saved before they close.
const SAVE_CHANGES: QuestionKind = QuestionKind {
    id: "documents.save-changes",
    description: "Whether documents, and solution and project files, with unsaved changes are saved before they close.",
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
    description: "Whether documents, and solution and project files, with unsaved changes are saved before Rustide exits.",
    answers: &[
        QuestionAnswer { permissions: &[&EXIT_RUSTIDE], ..SAVE },
        QuestionAnswer { permissions: &[&DISCARD_UNSAVED_WORK, &EXIT_RUSTIDE], ..DO_NOT_SAVE },
        CANCEL,
    ],
    user_only: None,
};

/// Whether they are saved before the solution closes or another one opens, for which an agent needs Open Solutions, whoever wanted it (RECENTSLN-012).
const SAVE_CHANGES_BEFORE_CLOSING_SOLUTION: QuestionKind = QuestionKind {
    id: "documents.save-changes-before-closing-solution",
    description: "Whether documents, and solution and project files, with unsaved changes are saved before the solution closes.",
    answers: &[
        QuestionAnswer { permissions: &[&OPEN_SOLUTIONS], ..SAVE },
        QuestionAnswer { permissions: &[&DISCARD_UNSAVED_WORK, &OPEN_SOLUTIONS], ..DO_NOT_SAVE },
        CANCEL,
    ],
    user_only: None,
};

/// Whether they are saved before projects are unloaded or loaded again, for which an agent needs Open Solutions, whoever wanted it (SECTX-057, SECTX-060).
const SAVE_CHANGES_BEFORE_UNLOADING: QuestionKind = QuestionKind {
    id: "documents.save-changes-before-unloading",
    description: "Whether documents with unsaved changes are saved before their projects are unloaded or loaded again.",
    answers: &[
        QuestionAnswer { permissions: &[&OPEN_SOLUTIONS], ..SAVE },
        QuestionAnswer { permissions: &[&DISCARD_UNSAVED_WORK, &OPEN_SOLUTIONS], ..DO_NOT_SAVE },
        CANCEL,
    ],
    user_only: None,
};

/// The answer that goes on and loses what documents keep nowhere else (MEMPROF-142).
pub(crate) const LOSE_CONTENTS: QuestionAnswer = QuestionAnswer { id: "close", permissions: &[&DELETE_FILES], is_default: false, is_way_out: false };

/// The answer that keeps the documents, where it is the safe one.
const KEEP_CONTENTS: QuestionAnswer = QuestionAnswer { is_default: true, ..CANCEL };

/// Whether a document closes with what it keeps nowhere else (MEMPROF-100).
const LOSE_BEFORE_CLOSING: QuestionKind = QuestionKind {
    id: "documents.lose-contents",
    description: "Whether a document closes although it keeps something that is nowhere else, such as memory snapshots.",
    answers: &[LOSE_CONTENTS, KEEP_CONTENTS],
    user_only: None,
};

/// Whether the solution closes, or another one opens, with what its documents keep nowhere else, for which an agent needs Open Solutions too (RECENTSLN-012).
const LOSE_BEFORE_CLOSING_SOLUTION: QuestionKind = QuestionKind {
    id: "documents.lose-contents-before-closing-solution",
    description: "Whether the solution closes although its documents keep something that is nowhere else, such as memory snapshots.",
    answers: &[QuestionAnswer { permissions: &[&DELETE_FILES, &OPEN_SOLUTIONS], ..LOSE_CONTENTS }, KEEP_CONTENTS],
    user_only: None,
};

/// Whether Rustide exits although documents keep something nowhere else (MEMPROF-100).
const LOSE_BEFORE_EXIT: QuestionKind = QuestionKind {
    id: "documents.lose-contents-before-exit",
    description: "Whether Rustide exits although documents keep something that is nowhere else, such as memory snapshots.",
    answers: &[QuestionAnswer { permissions: &[&DELETE_FILES, &EXIT_RUSTIDE], ..LOSE_CONTENTS }, KEEP_CONTENTS],
    user_only: None,
};

/// The questions about documents and what is unsaved in them.
const QUESTIONS: [QuestionKind; 11] = [
    SAVE_CHANGES,
    SAVE_CHANGES_BEFORE_CLOSING_SOLUTION,
    SAVE_CHANGES_BEFORE_UNLOADING,
    SAVE_CHANGES_BEFORE_EXIT,
    CHANGED_ON_DISK,
    SAVE_OVER_CHANGES,
    SAVE_OVER_CHANGES_BEFORE_CLOSING_SOLUTION,
    SAVE_OVER_CHANGES_BEFORE_EXIT,
    LOSE_BEFORE_CLOSING,
    LOSE_BEFORE_CLOSING_SOLUTION,
    LOSE_BEFORE_EXIT,
];

/// What closes, once nothing would be lost by it.
#[derive(Debug, Clone)]
enum Left {
    /// The documents that these views show, whose paths can change while they are saved (FILECMD-051).
    Documents(Vec<EntityId>),
    /// The solution, with all documents.
    Solution(ClosingSolution),
    /// The documents of projects that are unloaded or loaded again.
    Projects(ChangedLoading),
    /// Rustide.
    Rustide,
}

/// What the user or an agent wants to leave: documents, the solution, or Rustide.
#[derive(Debug, Clone)]
pub(crate) struct Leaving {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// What closes.
    left: Left,
    /// Who wants it, which a question that is asked again still says.
    origin: CommandOrigin,
}

/// What would be lost by leaving.
#[derive(Debug, Clone)]
pub(crate) struct Unsaved {
    /// The documents with unsaved changes, in tab order.
    pub documents: Vec<DocumentEntry>,
    /// The other files with unsaved changes, such as project files (BUILDCONFIG-052).
    pub files: Vec<PathBuf>,
}

impl Unsaved {
    /// Returns whether nothing would be lost.
    pub(crate) const fn is_empty(&self) -> bool {
        self.documents.is_empty() && self.files.is_empty()
    }

    /// Returns the paths of everything.
    pub(crate) fn paths(&self) -> BTreeSet<PathBuf> {
        self.documents.iter().map(|entry| entry.path().to_path_buf()).chain(self.files.iter().cloned()).collect()
    }

    /// Returns the list items of a question about it.
    fn items(&self, app: &App) -> Vec<QuestionItem> {
        QuestionItem::for_documents(&self.documents, app).into_iter().chain(changed_file_items(&self.files)).collect()
    }

    /// Checks that whoever wants to go on now could save the documents. An agent cannot save what is closed to it, and what it starts must not lose the changes
    /// either, so then nothing is done at all (GITBASE-098). The other files are left out when an agent saves, which keeps all open (BUILDCONFIG-054).
    ///
    /// # Errors
    ///
    /// Returns which documents are in the way, and why.
    pub(crate) fn check_access(&self, app: &App) -> Result<(), String> {
        let refusal = |entry: &DocumentEntry| Some(format!("{} has unsaved changes. {}", entry.full_name(app), entry.check_access(app).err()?));
        let refused = self.documents.iter().filter_map(refusal).collect::<Vec<_>>().join(" ");
        if refused.is_empty() { Ok(()) } else { Err(refused) }
    }
}

/// Registers the questions about unsaved changes.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_saving_questions(app: &mut App) -> Result<(), CommandError> {
    QUESTIONS.into_iter().try_for_each(|kind| QuestionService::register(app, kind).map_err(|_| CommandError::DuplicateId { id: CommandId::new(kind.id) }))
}

/// Checks that documents may close as far as the open question goes: while it is one about documents, or a dialog is in the way, none does. Behind another
/// question, such as the one before a difference is undone (COMPARE-108), a document closes when that needs no question of its own (QUESTION-036).
///
/// # Errors
///
/// Returns which question is open.
fn check_can_close(app: &mut App) -> Result<(), String> {
    let is_behind_another = QuestionService::open(app).is_some_and(|open| QUESTIONS.iter().all(|kind| kind.id != open.kind.id));
    if is_behind_another { Ok(()) } else { QuestionService::check_can_ask(app).map_err(|error| error.to_string()) }
}

/// Closes the document at `path` when it has no unsaved changes; otherwise asks first whether to save it.
///
/// # Errors
///
/// Returns why nothing happened: a question is open, or no document has this path.
pub(crate) fn close_or_ask(documents: &Entity<DocumentWell>, path: &Path, app: &mut App) -> Result<(), String> {
    check_can_close(app)?;
    let Some(entry) = documents.read(app).find(path).cloned() else {
        return Err(DocumentError::NotOpen { path: path.display().to_string() }.to_string());
    };
    if !documents.read(app).has_tab(path) {
        return Err(format!("{} has no tab of its own to close. It is open in a comparison.", entry.full_name(app)));
    }
    // A tab whose changes are no edits of a file asks in its own words (MERGEEDITOR-064).
    if let Some(asked) = entry.ask_before_closing(app) {
        return asked;
    }
    let origin = CommandDispatcher::origin(app);
    Leaving { documents: documents.clone(), left: Left::Documents(vec![entry.view().entity_id()]), origin }.leave_or_ask(app)
}

/// Closes `closed`, which are open in `documents`, when none of them has unsaved changes; otherwise asks once about all of them before any closes
/// (DOCWELL-059). With nothing to close it does nothing.
///
/// # Errors
///
/// Returns why nothing happened: a question is open, or a document is closed to the agent that wants this.
pub(crate) fn close_several_or_ask(documents: &Entity<DocumentWell>, closed: &[DocumentEntry], app: &mut App) -> Result<(), String> {
    if let [only] = closed {
        return close_or_ask(documents, only.path(), app);
    }
    check_can_close(app)?;
    let views = closed.iter().map(|entry| entry.view().entity_id()).collect();
    Leaving { documents: documents.clone(), left: Left::Documents(views), origin: CommandDispatcher::origin(app) }.leave_or_ask(app)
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

/// Exits Rustide when nothing has unsaved changes; otherwise asks first whether to save the documents and the solution and project files that have
/// (EXITING-005). File > Exit and closing the main window both come here. While a dialog waits for the user, nothing closes, and a user who wants to exit gets
/// that dialog in front (OPTIONS-006).
///
/// # Errors
///
/// Returns why nothing happened: a question or the options window is open.
pub(crate) fn exit_or_ask(documents: &Entity<DocumentWell>, app: &mut App) -> Result<(), String> {
    check_can_exit(app)?;
    let origin = CommandDispatcher::origin(app);
    Leaving { documents: documents.clone(), left: Left::Rustide, origin }.leave_or_ask(app)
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
    /// Returns the leaving of the solution `closing` with everything in `documents`, for whoever wants it now.
    pub(crate) fn of_solution(documents: Entity<DocumentWell>, closing: ClosingSolution, app: &App) -> Self {
        Self { documents, left: Left::Solution(closing), origin: CommandDispatcher::origin(app) }
    }

    /// Returns the leaving of the documents that close with `changed`, for whoever wants it now.
    pub(crate) fn of_projects(documents: Entity<DocumentWell>, changed: ChangedLoading, app: &App) -> Self {
        Self { documents, left: Left::Projects(changed), origin: CommandDispatcher::origin(app) }
    }

    /// Returns whether any document closes with the solution.
    pub(crate) fn has_files(&self, app: &App) -> bool {
        self.documents.read(app).documents().into_iter().any(|entry| entry.closes_with_solution(app))
    }

    /// Returns the documents that go, in tab order: those that were named, with those that no other tab shows then (COMPARE-109), those that close with the
    /// solution or the projects, or all when Rustide exits.
    fn documents_that_go<'app>(&self, app: &'app App) -> impl Iterator<Item = &'app DocumentEntry> {
        let (well, still_shown) = (self.documents.read(app), self.still_shown(app));
        well.documents().into_iter().filter(move |entry| match &self.left {
            Left::Documents(views) => {
                let view = entry.view().entity_id();
                views.contains(&view) || (!still_shown.contains(&view) && !well.has_tab(entry.path()))
            }
            Left::Solution(_) => entry.closes_with_solution(app),
            Left::Projects(changed) => changed.closes(entry, app),
            Left::Rustide => true,
        })
    }

    /// Returns the views of the documents that tabs which stay show beside something else. Closing the tab of such a document loses nothing (COMPARE-109).
    fn still_shown(&self, app: &App) -> HashSet<EntityId> {
        match &self.left {
            Left::Documents(views) => shown_beside(self.documents.read(app), views, app),
            Left::Solution(_) | Left::Projects(_) | Left::Rustide => HashSet::new(),
        }
    }

    /// Returns those of them that keep something nowhere else, each with what that is, as a question lists them.
    pub(crate) fn losses(&self, app: &App) -> Vec<QuestionItem> {
        self.documents_that_go(app).filter_map(|entry| entry.loss_on_closing(app)).collect()
    }

    /// Returns what has unsaved changes that would be lost: in the documents that close, or, when the solution closes or Rustide exits, in any document and in
    /// the solution and project files.
    pub(crate) fn unsaved(&self, app: &App) -> Unsaved {
        let still_shown = self.still_shown(app);
        let is_lost = |entry: &&DocumentEntry| entry.is_dirty(app) && !still_shown.contains(&entry.view().entity_id());
        let documents = self.documents_that_go(app).filter(is_lost).cloned().collect();
        let files = match &self.left {
            Left::Solution(_) | Left::Rustide => changed_files(app),
            Left::Documents(_) | Left::Projects(_) => Vec::new(),
        };
        Unsaved { documents, files }
    }

    /// Checks that what [`Self::leave_or_ask`] would do now could be done, for a command that has to find out something else before it.
    ///
    /// # Errors
    ///
    /// Returns why it could not ask, or why an agent cannot go on.
    pub(crate) fn check_can_go_on(&self, app: &mut App) -> Result<(), String> {
        let unsaved = self.unsaved(app);
        if unsaved.is_empty() && self.losses(app).is_empty() {
            return Ok(());
        }
        QuestionService::check_can_ask(app).map_err(|error| error.to_string())?;
        unsaved.check_access(app)
    }

    /// Closes what is left when nothing would be lost, and asks otherwise: first about unsaved changes, and then about what documents keep nowhere else.
    ///
    /// # Errors
    ///
    /// Returns why it could not ask, why an agent cannot go on, or why another solution cannot be opened now.
    pub(crate) fn leave_or_ask(self, app: &mut App) -> Result<(), String> {
        let unsaved = self.unsaved(app);
        if unsaved.is_empty() {
            return self.leave_or_ask_about_losses(BTreeSet::new(), app);
        }
        QuestionService::check_can_ask(app).map_err(|error| error.to_string())?;
        unsaved.check_access(app)?;
        if matches!(self.left, Left::Projects(_)) {
            ChangedLoading::check_unsaved(&unsaved.documents, app)?;
        }
        let question = self.question_about_unsaved(&unsaved, app);
        let (asked, checked) = (unsaved.paths(), self.clone());
        let check = move |_: &'static str, check_app: &mut App| checked.check_answer(check_app);
        let answered = move |answer: &'static str, answer_app: &mut App| self.answered(&asked, answer, answer_app);
        QuestionService::ask_with_check(app, question, check, answered).map(drop).map_err(|error| error.to_string())
    }

    /// Returns the question whether the changes of `unsaved` are saved.
    pub(crate) fn question_about_unsaved(&self, unsaved: &Unsaved, app: &App) -> Question {
        let kind = match &self.left {
            Left::Documents(_) => SAVE_CHANGES,
            Left::Solution(_) => SAVE_CHANGES_BEFORE_CLOSING_SOLUTION,
            Left::Projects(_) => SAVE_CHANGES_BEFORE_UNLOADING,
            Left::Rustide => SAVE_CHANGES_BEFORE_EXIT,
        };
        let items = if let Left::Projects(changed) = &self.left { changed.items(&unsaved.documents, app) } else { unsaved.items(app) };
        Question {
            kind: kind.id,
            origin: self.origin,
            title: "Rustide".into(),
            text: "Do you want to save the changes to these items?".into(),
            items,
            note: None,
            labels: vec![(SAVE.id, "Save".into()), (DO_NOT_SAVE.id, "Don't Save".into()), (CANCEL.id, "Cancel".into())],
        }
    }

    /// Returns the question whether `losses`, which documents keep nowhere else, may be lost.
    pub(crate) fn question_about_losses(&self, losses: Vec<QuestionItem>) -> Question {
        let (kind, title, label) = match &self.left {
            Left::Documents(views) => (LOSE_BEFORE_CLOSING, if views.len() == 1 { "Close Document" } else { "Close Documents" }, "Close"),
            Left::Solution(_) => (LOSE_BEFORE_CLOSING_SOLUTION, "Close Solution", "Close"),
            Left::Projects(changed) => {
                let (title, label) = changed.labels();
                (LOSE_BEFORE_CLOSING, title, label)
            }
            Left::Rustide => (LOSE_BEFORE_EXIT, "Exit Rustide", "Exit"),
        };
        Question {
            kind: kind.id,
            origin: self.origin,
            title: title.into(),
            text: "What is listed here is kept in the memory of Rustide only and will be lost.".into(),
            items: losses,
            note: None,
            labels: vec![(LOSE_CONTENTS.id, label.into()), (KEEP_CONTENTS.id, "Cancel".into())],
        }
    }

    /// Checks that whoever answers, or whoever has waited until something was saved, may have what follows, apart from what the answer itself needs
    /// (QUESTION-070). Whether an agent may still exit is checked where Rustide exits, because asking again needs no permission.
    ///
    /// # Errors
    ///
    /// Returns the sentence for the agent that may not.
    fn check_may_go_on(&self, app: &App) -> Result<(), String> {
        match &self.left {
            Left::Solution(closing) => closing.check_may_go_on(app),
            Left::Projects(changed) => changed.check_may_go_on(app),
            Left::Documents(_) | Left::Rustide => Ok(()),
        }
    }

    /// Checks that whoever answers may have what follows, and may save or lose what is unsaved by now: a document that is closed to an agent is neither saved
    /// nor lost by the answer of one, also when a person was asked (GITBASE-098, QUESTION-070). The way out is not checked.
    ///
    /// # Errors
    ///
    /// Returns the sentence for the agent that may not.
    fn check_answer(&self, app: &App) -> Result<(), String> {
        self.check_may_go_on(app)?;
        self.unsaved(app).check_access(app)
    }

    /// Returns whether what was to be left is still there. An answer about a solution in whose place there is another one is about nothing any more.
    fn is_still_there(&self, app: &App) -> bool {
        match &self.left {
            Left::Solution(closing) => closing.is_still_open(app),
            Left::Projects(changed) => changed.is_still_open(app),
            Left::Documents(_) | Left::Rustide => true,
        }
    }

    /// Carries out `answer` to the question that named the files at `asked`. When others are unsaved by now, nothing happens and the question comes again;
    /// when none is, there is nothing left to ask (QUESTION-022).
    fn answered(self, asked: &BTreeSet<PathBuf>, answer: &str, app: &mut App) {
        if answer == CANCEL.id || !self.is_still_there(app) {
            return;
        }
        let unsaved = self.unsaved(app);
        if unsaved.is_empty() || unsaved.paths() != *asked {
            self.leave_or_show_why_not(app);
        } else if let Err(message) = unsaved.check_access(app) {
            StatusMessage::set(app, message);
        } else if answer == SAVE.id {
            self.save_and_leave(unsaved, app);
        } else if let Err(message) = self.leave_or_ask_about_losses(asked.clone(), app) {
            StatusMessage::set(app, message);
        }
    }

    /// Closes what is left when nothing is lost that is nowhere else, and asks otherwise (MEMPROF-100). The unsaved changes of the files at `given_up` are
    /// given up already.
    ///
    /// # Errors
    ///
    /// Returns why it could not ask, or why another solution cannot be opened now.
    fn leave_or_ask_about_losses(self, given_up: BTreeSet<PathBuf>, app: &mut App) -> Result<(), String> {
        let losses = self.losses(app);
        if losses.is_empty() {
            return self.leave(app);
        }
        let question = self.question_about_losses(losses.clone());
        let checked = self.clone();
        let check = move |_: &'static str, check_app: &mut App| checked.check_answer(check_app);
        let answered = move |answer: &'static str, answer_app: &mut App| {
            if answer != LOSE_CONTENTS.id || !self.is_still_there(answer_app) {
                return;
            }
            // Something else may be lost by now (QUESTION-022).
            if self.losses(answer_app) != losses || self.unsaved(answer_app).paths() != given_up {
                self.leave_or_show_why_not(answer_app);
            } else if let Err(message) = self.leave(answer_app) {
                StatusMessage::set(answer_app, message);
            }
        };
        QuestionService::ask_with_check(app, question, check, answered).map(drop).map_err(|error| error.to_string())
    }

    /// Saves `unsaved`, then looks again: what was changed while the files were written is asked about, and nothing closes before (QUESTION-023). When a save
    /// fails, or another program has changed a file and the answer is Cancel (OUTSIDE-041), everything stays open, Rustide does not exit, and the status bar
    /// says why. All of it happens on behalf of whoever wanted it, or of the agent that gave the answer. The features start saving their files here, while the
    /// answer runs, for the same reason: a task would save as Rustide, which may write every file (BUILDCONFIG-054).
    fn save_and_leave(self, unsaved: Unsaved, app: &mut App) {
        let purpose = match &self.left {
            Left::Documents(_) => SavePurpose::SAVING,
            Left::Solution(closing) => closing.save_purpose(),
            Left::Projects(changed) => {
                let changed = changed.clone();
                SavePurpose::before(move |check_app| changed.check_may_go_on(check_app))
            }
            Left::Rustide => SavePurpose::EXITING,
        };
        let (has_files, documents) = (!unsaved.files.is_empty(), unsaved.documents.clone());
        let origin = CommandDispatcher::origin(app);
        let saving = start_saving(unsaved, purpose, app);
        app.spawn(async move |task_app| {
            let ended = saving.await;
            task_app.update(|saved_app| match ended {
                Ok(saved) => {
                    if saved.is_any_saved {
                        show_saved(saved_app);
                    }
                    if self.is_still_there(saved_app) {
                        CommandDispatcher::run_for(saved_app, saved.origin, |origin_app| self.leave_or_show_why_not(origin_app));
                    }
                }
                Err(problem) => show_failed_saves(problem.into_message(), &documents, (origin, has_files), saved_app),
            });
        })
        .detach();
    }

    /// Does what [`Leaving::leave_or_ask`] does where no command is there to say that it could not ask; the status bar says it then. This is for what comes
    /// after an answer, a save or a look at the disk, so an agent has to be allowed still to have it (RECENTSLN-012, MCPOPTIONS-066).
    pub(crate) fn leave_or_show_why_not(self, app: &mut App) {
        if let Err(message) = self.check_may_go_on(app).and_then(|()| self.leave_or_ask(app)) {
            StatusMessage::set(app, message);
        }
    }

    /// Does what [`Self::leave`] does, without looking up first whether an agent may use the next solution, which the caller has done.
    ///
    /// # Errors
    ///
    /// Returns why another solution cannot be opened now, so that the open one stays.
    pub(crate) fn leave_at_once(&self, app: &mut App) -> Result<(), String> {
        match &self.left {
            Left::Solution(closing) => closing.leave(&self.documents, app),
            Left::Documents(_) | Left::Projects(_) | Left::Rustide => self.leave(app),
        }
    }

    /// Closes the documents or the solution, unloads or loads the projects, or exits Rustide.
    ///
    /// # Errors
    ///
    /// Returns why another solution cannot be opened now, so that the open one stays, or why an agent may not exit any more.
    fn leave(&self, app: &mut App) -> Result<(), String> {
        match &self.left {
            Left::Documents(_) => {
                let closed: Vec<EntityId> = self.documents_that_go(app).map(|entry| entry.view().entity_id()).collect();
                let still_shown = self.still_shown(app);
                self.documents.update(app, |well, context| well.close_tabs(&closed, &still_shown, context));
            }
            Left::Solution(closing) => {
                let (expected, losses, leaving) = (self.unsaved(app).paths(), self.losses(app), self.clone());
                if !closing.look_first(move |found_app| leaving.leave_if_still(&expected, &losses, found_app), app) {
                    closing.leave(&self.documents, app)?;
                }
            }
            Left::Projects(changed) => {
                let closed: Vec<PathBuf> = self.documents_that_go(app).map(|entry| entry.path().to_path_buf()).collect();
                for path in closed {
                    if let Err(error) = self.documents.update(app, |well, context| well.close(&path, context)) {
                        tracing::debug!(%error, "the document of a project was closed already");
                    }
                }
                changed.carry_out(app);
            }
            Left::Rustide => {
                // The permission or MCP may have been switched off while the documents were saved (EXITING-020, MCPOPTIONS-041).
                AgentPermissions::check_going_on(app, &[&EXIT_RUSTIDE])?;
                exit_rustide(app);
            }
        }
        Ok(())
    }

    /// Closes the solution when the files at `expected`, and no others, are still the ones whose changes are lost by that, and `losses` is still all else that
    /// is lost, and otherwise asks again (QUESTION-022). For the time after a look at the disk.
    fn leave_if_still(self, expected: &BTreeSet<PathBuf>, losses: &[QuestionItem], app: &mut App) {
        let Left::Solution(closing) = &self.left else { return };
        if self.unsaved(app).paths() != *expected || self.losses(app) != losses {
            self.leave_or_show_why_not(app);
        } else if let Err(message) = closing.check_may_go_on(app).and_then(|()| closing.leave(&self.documents, app)) {
            StatusMessage::set(app, message);
        }
    }
}

/// Starts to save `unsaved` for `purpose`, on behalf of whoever this runs for, and returns the task that ends when all of it is saved, or with what is not. The
/// features start saving their files before this returns, because a task would save as Rustide, which may write every file (BUILDCONFIG-054).
pub(crate) fn start_saving(unsaved: Unsaved, purpose: SavePurpose, app: &mut App) -> Task<Result<SavedDocuments, SaveProblem>> {
    let has_files = !unsaved.files.is_empty();
    let saving_files = if has_files { save_changed_files(app) } else { Vec::new() };
    let saving = save_documents(unsaved.documents, purpose, app);
    app.spawn(async move |_| {
        let saved = saving.await;
        let mut failures = Vec::new();
        for task in saving_files {
            failures.extend(task.await.err());
        }
        match saved {
            Ok(saved) if failures.is_empty() => Ok(SavedDocuments { is_any_saved: saved.is_any_saved || has_files, ..saved }),
            Err(problem) if failures.is_empty() => Err(problem),
            Ok(_) => Err(SaveProblem::Failed(failures.join("; "))),
            Err(problem) => {
                failures.insert(0, problem.into_message());
                Err(SaveProblem::Failed(failures.join("; ")))
            }
        }
    })
}
