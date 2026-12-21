//! The questions whether documents with unsaved changes are saved before Git reads their files (GITBASE-050), and what they are about.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use gpui::App;
use rustide_commands::{CommandArguments, CommandError, CommandId, CommandOrigin};
use rustide_user_interface::{DocumentEntry, Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionService};

use crate::{COMMIT, operation_command::OperationCommand};

/// The answer that saves the listed documents and goes on.
pub(crate) const SAVE: QuestionAnswer = QuestionAnswer { id: "save", permissions: &[], is_default: true, is_way_out: false };

/// The answer that goes on with what is on disk. It loses nothing, because the documents keep their changes.
const DO_NOT_SAVE: QuestionAnswer = QuestionAnswer { id: "dont-save", permissions: &[], is_default: false, is_way_out: false };

/// The answer that starts nothing.
pub(crate) const CANCEL: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: false, is_way_out: true };

/// Whether documents are saved before their files are staged.
const SAVE_BEFORE_STAGING: QuestionKind = QuestionKind {
    id: "git.save-before-staging",
    description: "Whether documents with unsaved changes are saved before their files are staged.",
    answers: &[SAVE, DO_NOT_SAVE, CANCEL],
    user_only: None,
};

/// Whether documents are saved before a commit of all changes. What goes on from here commits, so for an agent that counts too (GITBASE-084).
const SAVE_BEFORE_COMMIT: QuestionKind = QuestionKind {
    id: "git.save-before-commit",
    description: "Whether documents with unsaved changes are saved before all changes are committed.",
    answers: &[QuestionAnswer { permissions: &[&COMMIT], ..SAVE }, QuestionAnswer { permissions: &[&COMMIT], ..DO_NOT_SAVE }, CANCEL],
    user_only: None,
};

/// Whether documents are saved before changes are undone (GITBASE-051). Going on loses nothing, because the documents keep their edits and the question
/// before undoing asks about the permission for an agent (GITBASE-084).
const SAVE_BEFORE_UNDO: QuestionKind = QuestionKind {
    id: "git.save-before-undo",
    description: "Whether documents with unsaved changes are saved before changes are undone.",
    answers: &[SAVE, DO_NOT_SAVE, CANCEL],
    user_only: None,
};

/// Whether documents are saved before `.gitignore` is changed (GITBASE-051). Editing an open file can be taken back with Undo, so answers need no permission.
const SAVE_BEFORE_IGNORE: QuestionKind = QuestionKind {
    id: "git.save-before-ignore",
    description: "Whether documents with unsaved changes are saved before .gitignore is changed.",
    answers: &[SAVE, DO_NOT_SAVE, CANCEL],
    user_only: None,
};

/// Whether documents are saved before changes are put aside in a stash (GITBASE-050).
const SAVE_BEFORE_STASH: QuestionKind = QuestionKind {
    id: "git.save-before-stash",
    description: "Whether documents with unsaved changes are saved before changes are stashed.",
    answers: &[SAVE, DO_NOT_SAVE, CANCEL],
    user_only: None,
};

/// Whether documents are saved before the changes of a stash are applied (GITBASE-051).
const SAVE_BEFORE_APPLY_STASH: QuestionKind = QuestionKind {
    id: "git.save-before-apply-stash",
    description: "Whether documents with unsaved changes are saved before the changes of a stash are applied.",
    answers: &[SAVE, DO_NOT_SAVE, CANCEL],
    user_only: None,
};

/// Whether documents are saved before the changes of a stash are popped (GITBASE-051).
const SAVE_BEFORE_POP_STASH: QuestionKind = QuestionKind {
    id: "git.save-before-pop-stash",
    description: "Whether documents with unsaved changes are saved before the changes of a stash are popped.",
    answers: &[SAVE, DO_NOT_SAVE, CANCEL],
    user_only: None,
};

/// Whether documents are saved before a branch is merged into the current one (GITBASE-051). What goes on from here merges, so for an agent that counts too.
const SAVE_BEFORE_MERGE: QuestionKind = QuestionKind {
    id: "git.save-before-merge",
    description: "Whether documents with unsaved changes are saved before a branch is merged.",
    answers: &[QuestionAnswer { permissions: &[&COMMIT], ..SAVE }, QuestionAnswer { permissions: &[&COMMIT], ..DO_NOT_SAVE }, CANCEL],
    user_only: None,
};

/// Whether documents are saved before the current branch is rebased (GITBASE-051). What goes on from here rebases, so for an agent that counts too.
const SAVE_BEFORE_REBASE: QuestionKind = QuestionKind {
    id: "git.save-before-rebase",
    description: "Whether documents with unsaved changes are saved before the current branch is rebased.",
    answers: &[QuestionAnswer { permissions: &[&COMMIT], ..SAVE }, QuestionAnswer { permissions: &[&COMMIT], ..DO_NOT_SAVE }, CANCEL],
    user_only: None,
};

/// Whether documents are saved before a branch is checked out or made (GITBASE-051). Going on loses nothing, because the documents keep their changes
/// (GITBASE-084).
const SAVE_BEFORE_CHECKOUT: QuestionKind = QuestionKind {
    id: "git.save-before-checkout",
    description: "Whether documents with unsaved changes are saved before a branch is checked out or created.",
    answers: &[SAVE, DO_NOT_SAVE, CANCEL],
    user_only: None,
};

/// From how many documents on the question says their number (QUESTION-013).
const COUNTED_DOCUMENTS: usize = 10;

/// What the question says follows the count when the documents keep their edits (GITBASE-051).
const EDITS_REST: &str = "Without saving, they stay in the documents as unsaved edits.";
/// What the question says follows the count before a commit (GITBASE-050).
const COMMIT_REST: &str = "Without saving, they are not part of the commit.";
/// What the question says follows the count before `.gitignore` is changed (GITBASE-051).
const IGNORE_REST: &str = "Without saving, the editors keep the edits that are not on disk.";
/// What the question says follows the count before changes are stashed (GITBASE-050).
const STASH_REST: &str = "Without saving, they are not part of the stash.";
/// What the question says follows the count before branches are merged (GITBASE-051).
const MERGE_REST: &str = "Without saving, they are not part of the merge.";
/// What the question says follows the count before files are staged (GITBASE-050).
const STAGE_REST: &str = "Without saving, they are not staged.";

/// Something the user or an agent wants Git to do, as long as it has not started because there may be something to ask first.
#[derive(Debug, Clone)]
pub(crate) struct WantedOperation {
    /// The command.
    pub(crate) command: OperationCommand,
    /// What it was run with.
    pub(crate) arguments: CommandArguments,
    /// The folder of the solution that was open.
    pub(crate) folder: Option<PathBuf>,
    /// The top folder of the repository that was shown.
    pub(crate) top_folder: PathBuf,
    /// Who wants it, which a question that is asked again still says.
    pub(crate) origin: CommandOrigin,
    /// The message that a commit takes instead of the message box: the message that was attempted when Git refused the commit for want of an author
    /// (GITBASE-043).
    pub(crate) message: Option<String>,
    /// Whether the operation is the one that the open branch dialog asked for, which stays open and shows Git's message when it fails (GITBRANCH-042).
    pub(crate) from_dialog: bool,
}

impl WantedOperation {
    /// Returns whether it is still about what is shown: the solution in `folder` and the repository with the top folder `top_folder`.
    pub(crate) fn is_for(&self, folder: Option<&Path>, top_folder: &Path) -> bool {
        self.folder.as_deref() == folder && self.top_folder == top_folder
    }

    /// Returns the question whether `unsaved` are saved first.
    pub(crate) fn question(&self, unsaved: &[DocumentEntry], app: &App) -> Question {
        let files = match unsaved.len() {
            1 => "This file has unsaved changes.".to_owned(),
            count if count >= COUNTED_DOCUMENTS => format!("{count} files have unsaved changes."),
            _ => "These files have unsaved changes.".to_owned(),
        };
        let wording = self.wording();
        Question {
            kind: wording.kind.id,
            origin: self.origin,
            title: wording.title.into(),
            text: format!("{files} {}", wording.rest).into(),
            items: QuestionItem::for_documents(unsaved, app),
            note: None,
            labels: vec![(SAVE.id, wording.save.into()), (DO_NOT_SAVE.id, wording.do_not_save.into()), (CANCEL.id, "Cancel".into())],
        }
    }

    /// Returns the words that the question of the operation uses (GITBASE-050, GITBASE-051).
    fn wording(&self) -> QuestionWording {
        match self.command {
            OperationCommand::CommitAll | OperationCommand::CommitStaged => {
                QuestionWording::new(SAVE_BEFORE_COMMIT, "Commit All", COMMIT_REST, "Save and Commit", "Commit Without Saving")
            }
            OperationCommand::UndoChanges => QuestionWording::new(SAVE_BEFORE_UNDO, "Undo Changes", EDITS_REST, "Save and Undo", "Undo Without Saving"),
            OperationCommand::IgnoreAndUntrack | OperationCommand::IgnoreFile | OperationCommand::IgnoreExtension => {
                QuestionWording::new(SAVE_BEFORE_IGNORE, "Ignore", IGNORE_REST, "Save and Ignore", "Ignore Without Saving")
            }
            OperationCommand::StashAll | OperationCommand::StashAllKeepStaged => {
                QuestionWording::new(SAVE_BEFORE_STASH, "Stash", STASH_REST, "Save and Stash", "Stash Without Saving")
            }
            OperationCommand::ApplyStash => QuestionWording::new(SAVE_BEFORE_APPLY_STASH, "Apply Stash", EDITS_REST, "Save and Apply", "Apply Without Saving"),
            OperationCommand::PopStash => QuestionWording::new(SAVE_BEFORE_POP_STASH, "Pop Stash", EDITS_REST, "Save and Pop", "Pop Without Saving"),
            OperationCommand::MergeBranch => QuestionWording::new(SAVE_BEFORE_MERGE, "Merge", MERGE_REST, "Save and Merge", "Merge Without Saving"),
            OperationCommand::RebaseBranch => QuestionWording::new(SAVE_BEFORE_REBASE, "Rebase", EDITS_REST, "Save and Rebase", "Rebase Without Saving"),
            OperationCommand::CheckoutBranch | OperationCommand::CheckoutRemoteBranch => QuestionWording::new(
                SAVE_BEFORE_CHECKOUT,
                "Checkout Branch",
                "Without saving, they are not part of the checkout.",
                "Save and Checkout",
                "Checkout Without Saving",
            ),
            OperationCommand::NewBranch => QuestionWording::new(
                SAVE_BEFORE_CHECKOUT,
                "New Branch",
                "Without saving, they are not part of the new branch.",
                "Save and Create Branch",
                "Create Branch Without Saving",
            ),
            OperationCommand::RenameBranch | OperationCommand::DeleteBranch | OperationCommand::RestoreBranch => QuestionWording::new(
                SAVE_BEFORE_CHECKOUT,
                "Branch",
                "Without saving, the editors keep the edits that are not on disk.",
                "Save and Continue",
                "Continue Without Saving",
            ),
            OperationCommand::Stage
            | OperationCommand::StageAll
            | OperationCommand::Unstage
            | OperationCommand::UnstageAll
            | OperationCommand::SetIdentity
            | OperationCommand::DeleteChangedFile
            | OperationCommand::StageRename
            | OperationCommand::DropStash
            | OperationCommand::DropAllStashes
            | OperationCommand::RestoreDroppedStash => QuestionWording::new(SAVE_BEFORE_STAGING, "Stage", STAGE_REST, "Save and Stage", "Stage Without Saving"),
        }
    }
}

/// The words that the question before an operation uses.
struct QuestionWording {
    /// The kind of the question.
    kind: QuestionKind,
    /// Its title.
    title: &'static str,
    /// What follows the count of files with unsaved changes.
    rest: &'static str,
    /// The label of the answer that saves.
    save: &'static str,
    /// The label of the answer that does not save.
    do_not_save: &'static str,
}

impl QuestionWording {
    /// Returns the words of the kind `kind` with the title `title`.
    const fn new(kind: QuestionKind, title: &'static str, rest: &'static str, save: &'static str, do_not_save: &'static str) -> Self {
        Self { kind, title, rest, save, do_not_save }
    }
}

/// Registers the questions of this file.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_saving_questions(app: &mut App) -> Result<(), CommandError> {
    [
        SAVE_BEFORE_STAGING,
        SAVE_BEFORE_COMMIT,
        SAVE_BEFORE_UNDO,
        SAVE_BEFORE_IGNORE,
        SAVE_BEFORE_STASH,
        SAVE_BEFORE_APPLY_STASH,
        SAVE_BEFORE_POP_STASH,
        SAVE_BEFORE_MERGE,
        SAVE_BEFORE_REBASE,
        SAVE_BEFORE_CHECKOUT,
    ]
    .into_iter()
    .try_for_each(|kind| QuestionService::register(app, kind).map_err(|_| CommandError::DuplicateId { id: CommandId::new(kind.id) }))
}

/// Returns the paths of `entries`.
pub(crate) fn paths_of(entries: &[DocumentEntry]) -> BTreeSet<PathBuf> {
    entries.iter().map(|entry| entry.path().to_path_buf()).collect()
}
