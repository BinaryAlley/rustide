//! The questions whether documents with unsaved changes are saved before Git reads or replaces their files (GITBASE-050, GITBASE-051), and what they are about.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::App;
use rustide_commands::{AgentPermission, CommandArguments, CommandError, CommandId, CommandOrigin};
use rustide_user_interface::{DISCARD_UNSAVED_WORK, DocumentEntry, PUSH, Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionService};

use crate::{AcceptedMerge, COMMIT, IndexPart, operation_command::OperationCommand};

/// The answer that saves the listed documents and goes on.
pub(crate) const SAVE: QuestionAnswer = QuestionAnswer { id: "save", permissions: &[], is_default: true, is_way_out: false };

/// The answer that goes on with what is on disk. It loses nothing, because the documents keep their changes.
const DO_NOT_SAVE: QuestionAnswer = QuestionAnswer { id: "dont-save", permissions: &[], is_default: false, is_way_out: false };

/// The answer that starts nothing.
pub(crate) const CANCEL: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: false, is_way_out: true };

/// The answers of a question before an operation that goes on over the files in the work tree without asking again, for which an agent needs Discard Unsaved
/// Work whether it saves or not (GITBASE-084). Cancel is the default, as nothing brings back what is lost (QUESTION-020).
const OVER_FILES_ANSWERS: &[QuestionAnswer] = &[
    QuestionAnswer { permissions: &[&DISCARD_UNSAVED_WORK], is_default: false, ..SAVE },
    QuestionAnswer { permissions: &[&DISCARD_UNSAVED_WORK], ..DO_NOT_SAVE },
    QuestionAnswer { is_default: true, ..CANCEL },
];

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
    answers: OVER_FILES_ANSWERS,
    user_only: None,
};

/// Whether documents are saved before the changes of a stash are popped (GITBASE-051).
const SAVE_BEFORE_POP_STASH: QuestionKind = QuestionKind {
    id: "git.save-before-pop-stash",
    description: "Whether documents with unsaved changes are saved before the changes of a stash are popped.",
    answers: OVER_FILES_ANSWERS,
    user_only: None,
};

/// Whether documents are saved before an operation that can replace files (GITBASE-051). What goes on from here pulls, aborts, continues or skips, so
/// for an agent that needs Commit (GITBASE-084, GITBASE-087).
const SAVE_BEFORE_OPERATION: QuestionKind = QuestionKind {
    id: "git.save-before-operation",
    description: "Whether documents with unsaved changes are saved before an operation that can replace their files runs.",
    answers: &[QuestionAnswer { permissions: &[&COMMIT], ..SAVE }, QuestionAnswer { permissions: &[&COMMIT], ..DO_NOT_SAVE }, CANCEL],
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

/// Whether documents are saved before a branch is checked out or made (GITBASE-051).
const SAVE_BEFORE_CHECKOUT: QuestionKind = QuestionKind {
    id: "git.save-before-checkout",
    description: "Whether documents with unsaved changes are saved before a branch is checked out or created.",
    answers: OVER_FILES_ANSWERS,
    user_only: None,
};

/// Whether documents are saved before a reset, squash or amend is undone (GITBASE-051, GITHISTORY-063). No other question follows, so what goes on from here
/// moves the branch, which needs Commit for an agent (GITBASE-084). Cancel is the default (QUESTION-020).
const SAVE_BEFORE_UNDO_BRANCH_CHANGE: QuestionKind = QuestionKind {
    id: "git.save-before-undo-branch-change",
    description: "Whether documents with unsaved changes are saved before a change of a branch is undone.",
    answers: &[
        QuestionAnswer { permissions: &[&COMMIT], is_default: false, ..SAVE },
        QuestionAnswer { permissions: &[&COMMIT], ..DO_NOT_SAVE },
        QuestionAnswer { is_default: true, ..CANCEL },
    ],
    user_only: None,
};

/// Whether documents are saved before a commit that is followed by a push or a sync (GITCHANGES-039). Both parts count for an agent (GITBASE-084).
const SAVE_BEFORE_COMMIT_AND_PUSH: QuestionKind = QuestionKind {
    id: "git.save-before-commit-and-push",
    description: "Whether documents with unsaved changes are saved before all changes are committed, pushed or synced.",
    answers: &[QuestionAnswer { permissions: &[&COMMIT, &PUSH], ..SAVE }, QuestionAnswer { permissions: &[&COMMIT, &PUSH], ..DO_NOT_SAVE }, CANCEL],
    user_only: None,
};

/// Whether documents are saved before a file in conflict is replaced by one side's version (GITCONFLICT-022). Replacing can be taken back with Undo in an
/// open editor, so answers need no permission of their own (GITBASE-084).
const SAVE_BEFORE_TAKE_SIDE: QuestionKind = QuestionKind {
    id: "git.save-before-take-side",
    description: "Whether documents with unsaved changes are saved before a conflicted file is replaced by one side's version.",
    answers: &[SAVE, DO_NOT_SAVE, CANCEL],
    user_only: None,
};

/// Whether documents are saved before an operation that can replace files, other than undoing changes (GITBASE-051). Going on without saving loses
/// nothing, because the documents keep their edits; the question that asks before the operation needs the permission for an agent (GITBASE-084).
const SAVE_BEFORE_REPLACE: QuestionKind = QuestionKind {
    id: "git.save-before-replace",
    description: "Whether documents with unsaved changes are saved before an operation that can replace their files.",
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
    /// The lines of the active comparison that it was run for, which stay the same when another tab is active by now (COMPARE-086).
    pub(crate) part: Option<Arc<IndexPart>>,
    /// The result of the merge editor that it was run for, as it was then (MERGEEDITOR-060).
    pub(crate) merge: Option<Arc<AcceptedMerge>>,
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

    /// Returns the permissions that an agent needs for `answer` to the question whether documents are saved first.
    pub(crate) fn answer_needs(&self, answer: &str) -> &'static [&'static AgentPermission] {
        question_words(self.command).kind.answers.iter().find(|known| known.id == answer).map_or(&[], |known| known.permissions)
    }

    /// Returns the question whether `unsaved` are saved first.
    pub(crate) fn question(&self, unsaved: &[DocumentEntry], app: &App) -> Question {
        let files = match unsaved.len() {
            1 => "This file has unsaved changes.".to_owned(),
            count if count >= COUNTED_DOCUMENTS => format!("{count} files have unsaved changes."),
            _ => "These files have unsaved changes.".to_owned(),
        };
        let words = question_words(self.command);
        Question {
            kind: words.kind.id,
            origin: self.origin,
            title: words.title.into(),
            text: format!("{files} {}", words.rest).into(),
            items: QuestionItem::for_documents(unsaved, app),
            note: None,
            labels: vec![
                (SAVE.id, format!("Save and {}", words.verb).into()),
                (DO_NOT_SAVE.id, format!("{} Without Saving", words.verb).into()),
                (CANCEL.id, "Cancel".into()),
            ],
        }
    }
}

/// The kind and words of the question before an operation of a command is saved for.
struct QuestionWords {
    /// The kind of question.
    kind: QuestionKind,
    /// The title of the question box.
    title: &'static str,
    /// The sentence that follows the number of files.
    rest: &'static str,
    /// The verb of the answers, such as `Commit` for `Save and Commit` and `Commit Without Saving`.
    verb: &'static str,
}

/// Returns the kind and words of the question before `command` runs.
#[expect(clippy::too_many_lines, reason = "the question of every operation and its words are chosen in one match so that none is missed")]
fn question_words(command: OperationCommand) -> QuestionWords {
    match command {
        OperationCommand::CommitAll | OperationCommand::CommitStaged => words(SAVE_BEFORE_COMMIT, "Commit All", COMMIT_REST, "Commit"),
        OperationCommand::CommitAndPush => words(SAVE_BEFORE_COMMIT_AND_PUSH, "Commit and Push", COMMIT_REST, "Commit"),
        OperationCommand::CommitAndSync => words(SAVE_BEFORE_COMMIT_AND_PUSH, "Commit and Sync", COMMIT_REST, "Commit"),
        OperationCommand::Sync => {
            words(SAVE_BEFORE_COMMIT_AND_PUSH, "Sync", "Without saving, the files on disk stay as they are, and Git may refuse the pull.", "Sync")
        }
        OperationCommand::Pull => {
            words(SAVE_BEFORE_OPERATION, "Pull", "Without saving, the files on disk stay as they are, and Git may refuse the pull.", "Pull")
        }
        OperationCommand::AbortOperation => {
            words(SAVE_BEFORE_OPERATION, "Abort", "Without saving, the files on disk stay as they are, and the edits stay in the documents.", "Abort")
        }
        OperationCommand::ContinueOperation => {
            words(SAVE_BEFORE_OPERATION, "Continue", "Without saving, the files on disk stay as they are, and the edits stay in the documents.", "Continue")
        }
        OperationCommand::SkipCommit => {
            words(SAVE_BEFORE_OPERATION, "Skip", "Without saving, the files on disk stay as they are, and the edits stay in the documents.", "Skip")
        }
        OperationCommand::KeepCurrent | OperationCommand::TakeIncoming => words(
            SAVE_BEFORE_TAKE_SIDE,
            if command == OperationCommand::KeepCurrent { "Keep Current (Local)" } else { "Take Incoming (Remote)" },
            "Without saving, the edits stay in the documents, if the editor keeps them.",
            "Replace",
        ),
        OperationCommand::UndoChanges => words(SAVE_BEFORE_UNDO, "Undo Changes", EDITS_REST, "Undo"),
        OperationCommand::CheckoutCommit => words(SAVE_BEFORE_REPLACE, "Checkout Commit", EDITS_REST, "Checkout"),
        OperationCommand::ResetBranch => words(SAVE_BEFORE_REPLACE, "Reset Branch", EDITS_REST, "Reset"),
        OperationCommand::RevertCommit => words(SAVE_BEFORE_REPLACE, "Revert Commit", EDITS_REST, "Revert"),
        OperationCommand::CherryPickCommit => words(SAVE_BEFORE_REPLACE, "Cherry-Pick Commit", EDITS_REST, "Cherry-Pick"),
        OperationCommand::UndoBranchChange => words(SAVE_BEFORE_UNDO_BRANCH_CHANGE, "Undo", EDITS_REST, "Undo"),
        OperationCommand::IgnoreAndUntrack | OperationCommand::IgnoreFile | OperationCommand::IgnoreExtension => {
            words(SAVE_BEFORE_IGNORE, "Ignore", IGNORE_REST, "Ignore")
        }
        OperationCommand::StashAll | OperationCommand::StashAllKeepStaged => words(SAVE_BEFORE_STASH, "Stash", STASH_REST, "Stash"),
        OperationCommand::ApplyStash => words(SAVE_BEFORE_APPLY_STASH, "Apply Stash", EDITS_REST, "Apply"),
        OperationCommand::PopStash => words(SAVE_BEFORE_POP_STASH, "Pop Stash", EDITS_REST, "Pop"),
        OperationCommand::MergeBranch => words(SAVE_BEFORE_MERGE, "Merge", MERGE_REST, "Merge"),
        OperationCommand::RebaseBranch => words(SAVE_BEFORE_REBASE, "Rebase", EDITS_REST, "Rebase"),
        OperationCommand::CheckoutBranch | OperationCommand::CheckoutRemoteBranch => {
            words(SAVE_BEFORE_CHECKOUT, "Checkout Branch", "Without saving, they are not part of the checkout.", "Checkout")
        }
        OperationCommand::NewBranch => words(SAVE_BEFORE_CHECKOUT, "New Branch", "Without saving, they are not part of the new branch.", "Create Branch"),
        OperationCommand::RenameBranch | OperationCommand::DeleteBranch | OperationCommand::RestoreBranch => {
            words(SAVE_BEFORE_CHECKOUT, "Branch", IGNORE_REST, "Continue")
        }
        OperationCommand::Stage
        | OperationCommand::StageAll
        | OperationCommand::Unstage
        | OperationCommand::UnstageAll
        | OperationCommand::StageDifference
        | OperationCommand::AcceptMerge
        | OperationCommand::UnstageDifference
        | OperationCommand::SetIdentity
        | OperationCommand::DeleteChangedFile
        | OperationCommand::StageRename
        | OperationCommand::DropStash
        | OperationCommand::DropAllStashes
        | OperationCommand::RestoreDroppedStash
        | OperationCommand::Fetch
        | OperationCommand::Push
        | OperationCommand::PushTags
        | OperationCommand::ForcePush
        | OperationCommand::AddRemote
        | OperationCommand::EditRemote
        | OperationCommand::RemoveRemote
        | OperationCommand::DeleteRemoteBranch
        | OperationCommand::SquashCommits
        | OperationCommand::NewTag
        | OperationCommand::DeleteTag
        | OperationCommand::PushTag
        | OperationCommand::UnsetUpstream
        | OperationCommand::AmendMessage => words(SAVE_BEFORE_STAGING, "Stage", STAGE_REST, "Stage"),
    }
}

/// Returns the question words that save with the verb `verb`, whose title is `title`, the sentence after the files is `rest`, for a question of `kind`.
const fn words(kind: QuestionKind, title: &'static str, rest: &'static str, verb: &'static str) -> QuestionWords {
    QuestionWords { kind, title, rest, verb }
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
        SAVE_BEFORE_UNDO_BRANCH_CHANGE,
        SAVE_BEFORE_OPERATION,
        SAVE_BEFORE_COMMIT_AND_PUSH,
        SAVE_BEFORE_REPLACE,
        SAVE_BEFORE_TAKE_SIDE,
    ]
    .into_iter()
    .try_for_each(|kind| QuestionService::register(app, kind).map_err(|_| CommandError::DuplicateId { id: CommandId::new(kind.id) }))
}

/// Returns the paths of `entries`.
pub(crate) fn paths_of(entries: &[DocumentEntry]) -> BTreeSet<PathBuf> {
    entries.iter().map(|entry| entry.path().to_path_buf()).collect()
}
