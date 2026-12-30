//! Saving documents without losing what another program has written into their files: [`save_documents`] (specs/shell/changes-outside.md, OUTSIDE-024,
//! OUTSIDE-031, OUTSIDE-040 to OUTSIDE-042, OUTSIDE-046, OUTSIDE-102 and OUTSIDE-105), and giving new documents a file (FILECMD-051).

use std::{fmt, mem, path::PathBuf, rc::Rc};

use gpui::{App, AsyncApp, Subscription, Task};
use rustide_commands::CommandOrigin;
use rustide_workspace::FileFingerprint;

use crate::{
    AwaitedAnswer, CommandDispatcher, DELETE_FILES, DocumentEntry, DocumentSave, EXIT_RUSTIDE, OPEN_SOLUTIONS, Question, QuestionAnswer, QuestionError,
    QuestionKind, SaveTarget, WritingStart,
    changed_on_disk::{item_for, load_replacing},
    document_commands::save_failure_message,
    failed_save::FailedSave,
    saving_as::{choose_file, save_to_file},
    saving_before_closing::{CANCEL, LOAD_FROM_DISK},
};

/// The answer that writes the document over the version of the other program.
const SAVE_MINE: QuestionAnswer = QuestionAnswer { id: "save-mine", permissions: &[&DELETE_FILES], is_default: false, is_way_out: false };

/// The answer that leaves everything as it is, which is also the default.
const SAVE_NOTHING: QuestionAnswer = QuestionAnswer { is_default: true, ..CANCEL };

/// Which version is kept when a document is saved whose file another program has changed (OUTSIDE-040).
pub(crate) const SAVE_OVER_CHANGES: QuestionKind = QuestionKind {
    id: "documents.save-over-changes",
    description: "Which version of a file is kept when a document is saved after another program changed its file: the document's, or the one on the disk.",
    answers: &[SAVE_MINE, LOAD_FROM_DISK, SAVE_NOTHING],
    user_only: None,
};

/// The same before Rustide exits. What goes on after the answer exits, so for an agent that counts too (QUESTION-062).
pub(crate) const SAVE_OVER_CHANGES_BEFORE_EXIT: QuestionKind = QuestionKind {
    id: "documents.save-over-changes-before-exit",
    description: "Which version of a file is kept when documents are saved before Rustide exits and another program changed the file.",
    answers: &[
        QuestionAnswer { permissions: &[&DELETE_FILES, &EXIT_RUSTIDE], ..SAVE_MINE },
        QuestionAnswer { permissions: &[&crate::DISCARD_UNSAVED_WORK, &EXIT_RUSTIDE], ..LOAD_FROM_DISK },
        SAVE_NOTHING,
    ],
    user_only: None,
};

/// The same before the solution closes or another one opens, for which an agent needs Open Solutions, whoever wanted it (RECENTSLN-012, OUTSIDE-103).
pub(crate) const SAVE_OVER_CHANGES_BEFORE_CLOSING_SOLUTION: QuestionKind = QuestionKind {
    id: "documents.save-over-changes-before-closing-solution",
    description: "Which version of a file is kept when documents are saved before the solution closes and another program changed the file.",
    answers: &[
        QuestionAnswer { permissions: &[&DELETE_FILES, &OPEN_SOLUTIONS], ..SAVE_MINE },
        QuestionAnswer { permissions: &[&crate::DISCARD_UNSAVED_WORK, &OPEN_SOLUTIONS], ..LOAD_FROM_DISK },
        SAVE_NOTHING,
    ],
    user_only: None,
};

/// Says why whoever answers may not let go on what waits for the saving.
type GoOnCheck = Rc<dyn Fn(&mut App) -> Result<(), String>>;

/// What documents are saved for, which decides what the question asks of an agent that answers it.
#[derive(Clone)]
pub struct SavePurpose {
    /// The kind of the question.
    kind: QuestionKind,
    /// What else is checked before an answer after which things go on.
    go_on_check: Option<GoOnCheck>,
}

impl fmt::Debug for SavePurpose {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("SavePurpose").field("kind", &self.kind.id).finish_non_exhaustive()
    }
}

impl SavePurpose {
    /// Rustide exits once the documents are saved.
    pub(crate) const EXITING: Self = Self { kind: SAVE_OVER_CHANGES_BEFORE_EXIT, go_on_check: None };
    /// The documents are saved and nothing follows from it that an agent would need more for.
    pub const SAVING: Self = Self { kind: SAVE_OVER_CHANGES, go_on_check: None };

    /// The documents are saved before something else, such as a build. `check` is called for each answer after which that would go on, on behalf of the one for
    /// whom it would, and returns why that one may not have it, if so. What it must not do is what [`crate::QuestionService`] says of a check.
    pub fn before(check: impl Fn(&mut App) -> Result<(), String> + 'static) -> Self {
        Self { kind: SAVE_OVER_CHANGES, go_on_check: Some(Rc::new(check)) }
    }

    /// The documents are saved before the solution closes or another one opens. `check` is what it is in [`Self::before`].
    pub(crate) fn closing_solution(check: impl Fn(&mut App) -> Result<(), String> + 'static) -> Self {
        Self { kind: SAVE_OVER_CHANGES_BEFORE_CLOSING_SOLUTION, ..Self::before(check) }
    }

    /// Returns whether something goes on once everything is saved, which one document that is not saved is enough to stop.
    pub(crate) fn is_waited_for(&self) -> bool {
        self.go_on_check.is_some() || self.kind.id == SAVE_OVER_CHANGES_BEFORE_EXIT.id
    }
}

/// What became of documents that nothing is in the way of any more ([`save_documents`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedDocuments {
    /// On whose behalf things go on now: whoever saved, or the agent that answered a person's question.
    pub origin: CommandOrigin,
    /// Whether any document was saved. When all were loaded from the disk instead, none was.
    pub is_any_saved: bool,
}

/// Why documents are not all saved ([`save_documents`]). What waited for them must not go on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveProblem {
    /// Some could not be saved or loaded, for this reason.
    Failed(String),
    /// Whoever was asked chose Cancel, and this says which files were not saved.
    Cancelled(String),
}

impl SaveProblem {
    /// Returns which files were not saved, and why.
    pub fn into_message(self) -> String {
        match self {
            Self::Failed(message) | Self::Cancelled(message) => message,
        }
    }
}

/// Why documents are not all saved, with the files that each reason names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FailedSaving {
    /// Some could not be saved or loaded.
    Failed(Vec<FailedSave>),
    /// Whoever was asked chose Cancel.
    Cancelled(FailedSave),
}

impl From<FailedSaving> for SaveProblem {
    fn from(failed: FailedSaving) -> Self {
        match failed {
            FailedSaving::Failed(failures) => Self::Failed(FailedSave::join(&failures)),
            FailedSaving::Cancelled(failure) => Self::Cancelled(failure.message),
        }
    }
}

/// Saves `documents` on behalf of whoever wants it now. Every way of saving goes through this, so this is the one place that decides whether to ask: when
/// another program has changed the file of one, nothing is written over it. The others are saved first, then one question lists those (OUTSIDE-040,
/// OUTSIDE-041):
///
/// - Save My Version writes them over exactly the versions that Rustide asked about. What changed again is asked about again (OUTSIDE-046).
/// - Load from Disk puts the versions of the disk into the documents, which are not unsaved any more then (OUTSIDE-024).
/// - Cancel leaves them as they are.
///
/// New documents without a file come last. The user is asked for the file of each with the dialog of the operating system, one after the other (FILECMD-051);
/// for an agent they stay unsaved, and the end says so (FILECMD-052).
///
/// The returned task ends when all of them are saved or loaded and what waited for that can go on, or with why it must not. The status bar is left to the
/// caller, except for what Load from Disk says. Dropping the task can stop what is not saved yet, and closes the question.
pub fn save_documents(documents: Vec<DocumentEntry>, purpose: SavePurpose, app: &mut App) -> Task<Result<SavedDocuments, SaveProblem>> {
    let saving = save_documents_by_file(documents, purpose, app);
    app.spawn(async move |_| saving.await.map_err(SaveProblem::from))
}

/// Does what [`save_documents`] does, and ends with the files that each reason names when not all were saved.
pub(crate) fn save_documents_by_file(documents: Vec<DocumentEntry>, purpose: SavePurpose, app: &mut App) -> Task<Result<SavedDocuments, FailedSaving>> {
    let mut round = SavingRound { purpose, origin: CommandDispatcher::origin(app), is_any_saved: false, failures: Vec::new(), watching: Vec::new() };
    let (files, new): (Vec<_>, Vec<_>) = documents.into_iter().partition(DocumentEntry::is_file_document);
    let saving = round.start(files.into_iter().map(|document| (document, None)).collect(), app);
    app.spawn(async move |task_app| {
        round.save_files(saving, task_app).await?;
        round.save_new(new, task_app).await?;
        round.end()
    })
}

/// An answer after which things go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    /// The documents are written over the versions of the other program.
    SaveMine,
    /// The versions of the disk are loaded.
    Load,
}

/// A document that is being saved, with the task that ends with how that went.
type SavingDocument = (DocumentEntry, Task<Result<DocumentSave, String>>);

/// The saving of some documents, from question to question.
struct SavingRound {
    /// What they are saved for.
    purpose: SavePurpose,
    /// On whose behalf.
    origin: CommandOrigin,
    /// Whether any was saved.
    is_any_saved: bool,
    /// What the status bar has to say about those that could not be saved or loaded.
    failures: Vec<FailedSave>,
    /// What notices that an agent may not have any more what follows the saving.
    watching: Vec<Subscription>,
}

impl SavingRound {
    /// Starts saving `documents`, each over the version with the fingerprint beside it too, if there is one. When an agent may not have any more what goes on
    /// after it, and no file was written yet, none is (FILEOP-218).
    fn start(&mut self, documents: Vec<(DocumentEntry, Option<FileFingerprint>)>, app: &mut App) -> Vec<SavingDocument> {
        let (writing_start, watching) = match self.purpose.go_on_check.clone() {
            Some(check) => WritingStart::with_check(app, self.origin, move |check_app| check(check_app)),
            None => (WritingStart::default(), Vec::new()),
        };
        self.watching = watching;
        let start = |save_app: &mut App| {
            documents
                .into_iter()
                .map(|(document, decided)| {
                    let saving = document.save_over(decided, writing_start.clone(), save_app);
                    (document, saving)
                })
                .collect()
        };
        CommandDispatcher::run_for(app, self.origin, start)
    }

    /// Waits for the documents in `saving`, and asks about those whose files another program has changed, until each is saved or loaded.
    ///
    /// # Errors
    ///
    /// Returns that the answer is Cancel, or why Rustide cannot ask.
    async fn save_files(&mut self, mut saving: Vec<SavingDocument>, app: &mut AsyncApp) -> Result<(), FailedSaving> {
        loop {
            let changed = self.finish(saving, app).await;
            if changed.is_empty() {
                return Ok(());
            }
            match self.ask(&changed, app).await? {
                Answer::SaveMine => {
                    // What has no unsaved edits any more needs no saving.
                    let decided = changed.into_iter().map(|(document, fingerprint)| (document, Some(fingerprint)));
                    saving = app.update(|save_app| {
                        let unsaved = decided.filter(|(document, _)| document.is_dirty(save_app)).collect();
                        self.start(unsaved, save_app)
                    });
                }
                Answer::Load => {
                    let loaded: Vec<DocumentEntry> = changed.into_iter().map(|(document, _)| document).collect();
                    let files = paths_of(&loaded);
                    let answering = self.origin;
                    let loading = app.update(|load_app| CommandDispatcher::run_for(load_app, answering, |origin_app| load_replacing(loaded, origin_app)));
                    if let Err(message) = loading.await {
                        self.failures.push(FailedSave { message, files });
                    }
                    return Ok(());
                }
            }
        }
    }

    /// Saves the documents `new`, which have no file, each to the one that the user chooses for it (FILECMD-051). When something waits for all of them, nothing
    /// more is asked once one stays unsaved; otherwise the others are saved all the same.
    ///
    /// # Errors
    ///
    /// Returns which of them were not saved because the user chose no file.
    async fn save_new(&mut self, new: Vec<DocumentEntry>, app: &mut AsyncApp) -> Result<(), FailedSaving> {
        let (mut without_file, mut files) = (Vec::new(), Vec::new());
        for document in new {
            if self.purpose.is_waited_for() && !(self.failures.is_empty() && without_file.is_empty()) {
                break;
            }
            let name = app.update(|name_app| CommandDispatcher::run_for(name_app, self.origin, |origin_app| document.full_name(origin_app)));
            let own_path = document.path().to_path_buf();
            if matches!(self.origin, CommandOrigin::Agent(_)) {
                let message = save_failure_message(name, "it has no file yet, and only the user can choose one");
                self.failures.push(FailedSave { message, files: vec![own_path] });
                continue;
            }
            let asked = app.update(|ask_app| CommandDispatcher::run_for(ask_app, self.origin, |origin_app| choose_file(&document, origin_app)));
            let chosen = match asked {
                Ok(choosing) => choosing.await,
                Err(reason) => Err(reason),
            };
            let mut named = vec![own_path];
            let saved = match chosen {
                Ok(Some(path)) => {
                    named.push(path.clone());
                    // The dialog has asked about a file that is there.
                    let target = SaveTarget { path, may_replace: true };
                    let saving =
                        app.update(|save_app| CommandDispatcher::run_for(save_app, self.origin, |origin_app| save_to_file(document, target, origin_app)));
                    saving.await
                }
                Ok(None) => {
                    without_file.push(name);
                    files.append(&mut named);
                    continue;
                }
                Err(reason) => Err(SaveProblem::Failed(save_failure_message(name, &reason))),
            };
            match saved {
                Ok(()) => self.is_any_saved = true,
                Err(problem) => self.failures.push(FailedSave { message: problem.into_message(), files: named }),
            }
        }
        if without_file.is_empty() || !self.failures.is_empty() {
            return Ok(());
        }
        let verb = if without_file.len() == 1 { "was" } else { "were" };
        let message = format!("{} {verb} not saved, because no file was chosen.", without_file.join(", "));
        Err(FailedSaving::Cancelled(FailedSave { message, files }))
    }

    /// Waits until everything in `saving` has ended, and returns the documents that were not saved because another program has changed their files, with the
    /// fingerprints of what those hold.
    async fn finish(&mut self, saving: Vec<SavingDocument>, app: &mut AsyncApp) -> Vec<(DocumentEntry, FileFingerprint)> {
        let mut changed = Vec::new();
        for (document, task) in saving {
            match task.await {
                Ok(DocumentSave::Saved) => self.is_any_saved = true,
                Ok(DocumentSave::ChangedOnDisk(fingerprint)) => changed.push((document, fingerprint)),
                Err(reason) => {
                    let name = app.update(|name_app| CommandDispatcher::run_for(name_app, self.origin, |origin_app| document.full_name(origin_app)));
                    self.failures.push(FailedSave { message: save_failure_message(name, &reason), files: vec![document.path().to_path_buf()] });
                }
            }
        }
        changed
    }

    /// Asks which version of the files in `changed` is kept, and returns the answer. From then on everything is done on behalf of whoever counts as giving it.
    ///
    /// # Errors
    ///
    /// Returns that the answer is Cancel, or why Rustide cannot ask now, such as because another question is open.
    async fn ask(&mut self, changed: &[(DocumentEntry, FileFingerprint)], app: &mut AsyncApp) -> Result<Answer, FailedSaving> {
        let documents: Vec<DocumentEntry> = changed.iter().map(|(document, _)| document.clone()).collect();
        let asked = match app.update(|ask_app| self.ask_about(documents.clone(), ask_app)) {
            Ok(asked) => asked,
            Err(error) => {
                let mut failures = mem::take(&mut self.failures);
                failures.push(FailedSave { message: format!("{} {error}", not_saved_message(&documents)), files: paths_of(&documents) });
                return Err(FailedSaving::Failed(failures));
            }
        };
        let Some((answer, origin)) = asked.given().await else { return Err(self.cancelled(&documents)) };
        self.origin = origin;
        if answer == SAVE_MINE.id {
            Ok(Answer::SaveMine)
        } else if answer == LOAD_FROM_DISK.id {
            Ok(Answer::Load)
        } else {
            Err(self.cancelled(&documents))
        }
    }

    /// Opens the question about `documents`, which closes when nobody waits for its answer any more.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be asked.
    fn ask_about(&self, documents: Vec<DocumentEntry>, app: &mut App) -> Result<AwaitedAnswer, QuestionError> {
        let question = question_about(&documents, &self.purpose, self.origin, app);
        let go_on_check = self.purpose.go_on_check.clone();
        let check = move |answer: &'static str, check_app: &mut App| {
            // Load from Disk writes no file, and loads those that whoever answers may use (OUTSIDE-105).
            if answer == SAVE_MINE.id {
                documents.iter().try_for_each(|document| {
                    document.check_access(check_app).map_err(|refusal| save_failure_message(document.full_name(check_app), &refusal))
                })?;
            }
            go_on_check.as_ref().map_or(Ok(()), |check| check(check_app))
        };
        AwaitedAnswer::ask(app, question, check)
    }

    /// Returns what the saving ends with when `documents` stay as they are.
    fn cancelled(&mut self, documents: &[DocumentEntry]) -> FailedSaving {
        if self.failures.is_empty() {
            return FailedSaving::Cancelled(FailedSave { message: not_saved_message(documents), files: paths_of(documents) });
        }
        FailedSaving::Failed(mem::take(&mut self.failures))
    }

    /// Returns what the saving ends with when nothing is left to do.
    ///
    /// # Errors
    ///
    /// Returns what could not be saved or loaded.
    fn end(self) -> Result<SavedDocuments, FailedSaving> {
        if self.failures.is_empty() {
            Ok(SavedDocuments { origin: self.origin, is_any_saved: self.is_any_saved })
        } else {
            Err(FailedSaving::Failed(self.failures))
        }
    }
}

/// Returns the paths of `documents`.
fn paths_of(documents: &[DocumentEntry]) -> Vec<PathBuf> {
    documents.iter().map(|document| document.path().to_path_buf()).collect()
}

/// Returns the question which version of the files of `documents` is kept, which `origin` causes by saving for `purpose` (OUTSIDE-040).
fn question_about(documents: &[DocumentEntry], purpose: &SavePurpose, origin: CommandOrigin, app: &App) -> Question {
    let text = if documents.len() == 1 {
        "Another program changed this file after you opened or last saved it. Saving replaces that version with yours, and it cannot be brought back."
    } else {
        "Another program changed these files after you opened or last saved them. Saving replaces those versions with yours, and they cannot be brought back."
    };
    Question {
        kind: purpose.kind.id,
        origin,
        title: "Save Changed Files".into(),
        text: text.into(),
        items: documents.iter().map(|document| item_for(document, app)).collect(),
        note: None,
        labels: vec![(SAVE_MINE.id, "Save My Version".into()), (LOAD_FROM_DISK.id, "Load from Disk".into()), (SAVE_NOTHING.id, "Cancel".into())],
    }
}

/// Returns the sentence that says that `documents` were not saved because another program has changed their files.
fn not_saved_message(documents: &[DocumentEntry]) -> String {
    let paths: Vec<String> = documents.iter().map(|document| document.path().display().to_string()).collect();
    let verb = if documents.len() == 1 { "was" } else { "were" };
    format!("{} {verb} not saved, because another program has changed what is on the disk.", paths.join(", "))
}
