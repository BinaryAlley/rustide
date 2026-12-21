//! The questions before a force push, an abort, replacing a conflicted file that was edited, removing a remote or deleting a remote branch, and after a
//! refused push (GITREMOTE-042, GITREMOTE-044, GITREMOTE-060, GITCONFLICT-022, GITCONFLICT-030, GITBRANCH-053).

use std::{ffi::OsString, path::PathBuf};

use gpui::{App, SharedString};
use rustide_commands::{CommandError, CommandId, CommandOrigin};
use rustide_user_interface::{DISCARD_UNSAVED_WORK, PUSH, Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionService};

use crate::{COMMIT, ConflictSide, OngoingOperationKind, Remote, RepositoryPath, RepositorySnapshot, ServerCommit};

/// The identifier of the question before a force push (GITREMOTE-044).
pub(crate) const FORCE_PUSH_KIND: &str = "git.force-push";

/// The identifier of the question before an abort (GITCONFLICT-030).
pub(crate) const ABORT_OPERATION_KIND: &str = "git.abort-operation";

/// The identifier of the question before replacing a conflicted file that was edited (GITCONFLICT-022).
pub(crate) const REPLACE_CONFLICTED_FILE_KIND: &str = "git.replace-conflicted-file";

/// The identifier of the question before removing a remote (GITREMOTE-060).
pub(crate) const REMOVE_REMOTE_KIND: &str = "git.remove-remote";

/// The identifier of the question before deleting a branch on a server (GITBRANCH-053).
pub(crate) const DELETE_REMOTE_BRANCH_KIND: &str = "git.delete-remote-branch";

/// The identifier of the question after a push that the server refused (GITREMOTE-042).
pub(crate) const PUSH_FAILED_KIND: &str = "git.push-failed";

/// The answer that force pushes.
pub(crate) const FORCE_PUSH_ANSWER: &str = "force-push";

/// The answer that aborts the operation in progress.
pub(crate) const ABORT_ANSWER: &str = "abort";

/// The answer that replaces the conflicted file by the side's version.
pub(crate) const REPLACE_ANSWER: &str = "replace";

/// The answer that removes the remote.
pub(crate) const REMOVE_REMOTE_ANSWER: &str = "remove";

/// The answer that deletes the branch on the server.
pub(crate) const DELETE_REMOTE_BRANCH_ANSWER: &str = "delete";

/// The answer that pulls and then pushes again after a refused push (GITREMOTE-042).
pub(crate) const PULL_THEN_PUSH_ANSWER: &str = "pull-then-push";

/// The answer that only pulls after a refused push (GITREMOTE-042).
pub(crate) const PULL_ANSWER: &str = "pull";

/// The answer that starts nothing.
const CANCEL_ANSWER: &str = "cancel";

/// The default answer and way out of the questions that lose work (QUESTION-020, QUESTION-021).
const CANCEL: QuestionAnswer = QuestionAnswer { id: CANCEL_ANSWER, permissions: &[], is_default: true, is_way_out: true };

/// The way out of a question whose default answer loses nothing, such as the one after a refused push (GITREMOTE-042, QUESTION-021).
const CANCEL_NOT_DEFAULT: QuestionAnswer = QuestionAnswer { id: CANCEL_ANSWER, permissions: &[], is_default: false, is_way_out: true };

/// The answer that force pushes. For an agent it needs Push (GITBASE-087).
const FORCE_PUSH: QuestionAnswer = QuestionAnswer { id: FORCE_PUSH_ANSWER, permissions: &[&PUSH], is_default: false, is_way_out: false };

/// The answer that aborts the operation in progress. For an agent it needs Commit (GITBASE-087).
const ABORT: QuestionAnswer = QuestionAnswer { id: ABORT_ANSWER, permissions: &[&COMMIT], is_default: false, is_way_out: false };

/// The answer that replaces a conflicted file that was edited. For an agent it needs Discard Unsaved Work (GITBASE-087).
const REPLACE: QuestionAnswer = QuestionAnswer { id: REPLACE_ANSWER, permissions: &[&DISCARD_UNSAVED_WORK], is_default: false, is_way_out: false };

/// The answer that removes a remote. Only the user can answer (GITBASE-087).
const REMOVE_REMOTE_ANSWER_VALUE: QuestionAnswer = QuestionAnswer { id: REMOVE_REMOTE_ANSWER, permissions: &[], is_default: false, is_way_out: false };

/// The answer that deletes a branch on a server. For an agent it needs Push (GITBASE-087).
const DELETE_REMOTE_BRANCH: QuestionAnswer = QuestionAnswer { id: DELETE_REMOTE_BRANCH_ANSWER, permissions: &[&PUSH], is_default: false, is_way_out: false };

/// The default answer after a refused push: pulls and then pushes again. For an agent it needs Commit and Push (GITREMOTE-042, GITBASE-087).
const PULL_THEN_PUSH: QuestionAnswer = QuestionAnswer { id: PULL_THEN_PUSH_ANSWER, permissions: &[&COMMIT, &PUSH], is_default: true, is_way_out: false };

/// The answer that only pulls after a refused push. For an agent it needs Commit (GITBASE-087).
const PULL: QuestionAnswer = QuestionAnswer { id: PULL_ANSWER, permissions: &[&COMMIT], is_default: false, is_way_out: false };

/// The question before a force push (GITREMOTE-044, GITBASE-060).
const FORCE_PUSH_QUESTION: QuestionKind = QuestionKind {
    id: FORCE_PUSH_KIND,
    description: "Whether the branch on the server is replaced by a force push, which removes the commits there that the branch does not have.",
    answers: &[FORCE_PUSH, CANCEL],
    user_only: None,
};

/// The question before an abort (GITCONFLICT-030, GITBASE-060).
const ABORT_QUESTION: QuestionKind = QuestionKind {
    id: ABORT_OPERATION_KIND,
    description: "Whether the merge, rebase, cherry-pick or revert in progress is aborted, which loses conflicts already resolved.",
    answers: &[ABORT, CANCEL],
    user_only: None,
};

/// The question before replacing a conflicted file that was edited (GITCONFLICT-022, GITBASE-060).
const REPLACE_CONFLICTED_FILE: QuestionKind = QuestionKind {
    id: REPLACE_CONFLICTED_FILE_KIND,
    description: "Whether a conflicted file that was edited since the conflict arose is replaced by one side's version, which loses those edits.",
    answers: &[REPLACE, CANCEL],
    user_only: None,
};

/// The question before removing a remote (GITREMOTE-060). Only the user changes remotes (GITBASE-087).
const REMOVE_REMOTE: QuestionKind = QuestionKind {
    id: REMOVE_REMOTE_KIND,
    description: "Whether a remote is removed from the repository.",
    answers: &[REMOVE_REMOTE_ANSWER_VALUE, CANCEL],
    user_only: Some("Only the user can change the remotes of a repository."),
};

/// The question before deleting a branch on a server (GITBRANCH-053, GITBASE-060).
const DELETE_REMOTE_BRANCH_QUESTION: QuestionKind = QuestionKind {
    id: DELETE_REMOTE_BRANCH_KIND,
    description: "Whether a branch on a server is deleted.",
    answers: &[DELETE_REMOTE_BRANCH, CANCEL],
    user_only: None,
};

/// The question after a push that the server refused because its branch has commits the checked-out branch does not have (GITREMOTE-042).
const PUSH_FAILED: QuestionKind = QuestionKind {
    id: PUSH_FAILED_KIND,
    description: "Whether the commits on the server are brought into the branch and the push is tried again, or the push is forced after its question.",
    answers: &[PULL_THEN_PUSH, PULL, FORCE_PUSH, CANCEL_NOT_DEFAULT],
    user_only: None,
};

/// Registers the questions of this file.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_server_questions(app: &mut App) -> Result<(), CommandError> {
    [FORCE_PUSH_QUESTION, ABORT_QUESTION, REPLACE_CONFLICTED_FILE, REMOVE_REMOTE, DELETE_REMOTE_BRANCH_QUESTION, PUSH_FAILED]
        .into_iter()
        .try_for_each(|kind| QuestionService::register(app, kind).map_err(|_| CommandError::DuplicateId { id: CommandId::new(kind.id) }))
}

/// What the question before a force push names, and what a question that is answered must still find (GITREMOTE-044, GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ForcePushFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The remote.
    pub(crate) remote: String,
    /// The branch on the remote.
    pub(crate) branch: String,
    /// The commits that the branch on the server has and the checked-out branch does not.
    pub(crate) server_commits: Vec<ServerCommit>,
}

impl ForcePushFacts {
    /// Returns the facts of forcing `branch` to `remote` in `snapshot`.
    pub(crate) fn new(snapshot: &RepositorySnapshot, remote: &str, branch: &str) -> Self {
        let server_commits = snapshot.remote_ahead(remote, branch).map_or_default(|ahead| ahead.commits.clone());
        Self { top_folder: snapshot.top_folder.clone(), remote: remote.to_owned(), branch: branch.to_owned(), server_commits }
    }
}

/// Returns the question before a force push (GITREMOTE-044, GITBASE-060).
pub(crate) fn force_push_question(facts: &ForcePushFacts, origin: CommandOrigin) -> Question {
    let (text, items) = if facts.server_commits.is_empty() {
        (format!("Force pushing replaces the branch {} on {}.", facts.branch, facts.remote), Vec::new())
    } else {
        let count = facts.server_commits.len();
        let commits = if count == 1 { "1 commit".to_owned() } else { format!("{count} commits") };
        let items = facts
            .server_commits
            .iter()
            .map(|commit| QuestionItem::new(SharedString::from(commit.short_id.clone())).with_detail(format!("{}: {}", commit.author, commit.summary)))
            .collect();
        (format!("Force pushing replaces the branch {} on {} and removes {commits} from the server:", facts.branch, facts.remote), items)
    };
    Question {
        kind: FORCE_PUSH_KIND,
        origin,
        title: "Force Push".into(),
        text: text.into(),
        items,
        note: Some("The server's branch is replaced only if it is still at the commit Rustide last showed and the fetched commits were part of it.".into()),
        labels: vec![(FORCE_PUSH_ANSWER, "Force Push".into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}

/// What the question before an abort names, and what a question that is answered must still find (GITCONFLICT-030, GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AbortFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// What is in progress.
    pub(crate) operation: OngoingOperationKind,
}

impl AbortFacts {
    /// Returns the facts of aborting `operation` in `snapshot`.
    pub(crate) fn new(snapshot: &RepositorySnapshot, operation: OngoingOperationKind) -> Self {
        Self { top_folder: snapshot.top_folder.clone(), operation }
    }
}

/// Returns the name of `kind` as a sentence names it.
const fn operation_name(kind: OngoingOperationKind) -> &'static str {
    match kind {
        OngoingOperationKind::Merge => "merge",
        OngoingOperationKind::Rebase => "rebase",
        OngoingOperationKind::CherryPick => "cherry-pick",
        OngoingOperationKind::Revert => "revert",
    }
}

/// Returns the title of the question before an abort.
const fn abort_title(kind: OngoingOperationKind) -> &'static str {
    match kind {
        OngoingOperationKind::Merge => "Abort Merge",
        OngoingOperationKind::Rebase => "Abort Rebase",
        OngoingOperationKind::CherryPick => "Abort Cherry-pick",
        OngoingOperationKind::Revert => "Abort Revert",
    }
}

/// Returns the question before aborting `facts.operation` (GITCONFLICT-030).
pub(crate) fn abort_question(facts: &AbortFacts, origin: CommandOrigin) -> Question {
    let name = operation_name(facts.operation);
    Question {
        kind: ABORT_OPERATION_KIND,
        origin,
        title: abort_title(facts.operation).into(),
        text: format!(
            "Aborting the {name} puts the branch and its files back to how they were before it started. Conflicts that were already resolved are lost."
        )
        .into(),
        items: Vec::new(),
        note: Some("Changes that were uncommitted before a merge may not come back exactly.".into()),
        labels: vec![(ABORT_ANSWER, "Abort".into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}

/// What the question before replacing a conflicted file names, and what a question that is answered must still find (GITCONFLICT-022, GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReplaceFileFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The file in conflict.
    pub(crate) path: RepositoryPath,
    /// The side whose version is kept.
    pub(crate) side: ConflictSide,
    /// The hash of the file's content when the question was asked, which says whether it was edited again.
    pub(crate) content_hash: Option<u64>,
}

impl ReplaceFileFacts {
    /// Returns the facts of replacing `path` in `snapshot` by `side`.
    pub(crate) fn new(snapshot: &RepositorySnapshot, path: RepositoryPath, side: ConflictSide) -> Self {
        let content_hash = snapshot.conflict_hashes.get(&path).copied();
        Self { top_folder: snapshot.top_folder.clone(), path, side, content_hash }
    }
}

/// Returns the label of the button that replaces a conflicted file by `side` (GITCONFLICT-020, GITCONFLICT-022).
pub(crate) const fn replace_label(side: ConflictSide) -> &'static str {
    match side {
        ConflictSide::Current => "Keep Current (Local)",
        ConflictSide::Incoming => "Take Incoming (Remote)",
    }
}

/// Returns the question before replacing a conflicted file that was edited since the conflict arose (GITCONFLICT-022, GITBASE-060).
pub(crate) fn replace_file_question(snapshot: &RepositorySnapshot, facts: &ReplaceFileFacts, origin: CommandOrigin) -> Question {
    let shown = facts.path.to_shown_text();
    let action = match facts.side {
        ConflictSide::Current => "Keeping the current version replaces it",
        ConflictSide::Incoming => "Taking the incoming version replaces it",
    };
    let mut bytes = snapshot.top_folder.as_os_str().as_encoded_bytes().to_vec();
    bytes.push(b'/');
    bytes.extend_from_slice(facts.path.as_bytes());
    let absolute = PathBuf::from(OsString::from(String::from_utf8_lossy(&bytes).into_owned()));
    let name = shown.rsplit('/').next().unwrap_or(&shown);
    let items = vec![QuestionItem::new(SharedString::from(name.to_owned())).with_path(absolute)];
    Question {
        kind: REPLACE_CONFLICTED_FILE_KIND,
        origin,
        title: replace_label(facts.side).into(),
        text: format!("{shown} was edited after the conflict arose. {action}, and those edits are lost.").into(),
        items,
        note: None,
        labels: vec![(REPLACE_ANSWER, replace_label(facts.side).into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}

/// What the question before removing a remote names, and what a question that is answered must still find (GITREMOTE-060, GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RemoveRemoteFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The remote as it was.
    pub(crate) remote: Remote,
}

impl RemoveRemoteFacts {
    /// Returns the facts of removing `remote` from `snapshot`.
    pub(crate) fn new(snapshot: &RepositorySnapshot, remote: Remote) -> Self {
        Self { top_folder: snapshot.top_folder.clone(), remote }
    }
}

/// Returns the question before removing a remote (GITREMOTE-060).
pub(crate) fn remove_remote_question(facts: &RemoveRemoteFacts, origin: CommandOrigin) -> Question {
    let name = &facts.remote.name;
    Question {
        kind: REMOVE_REMOTE_KIND,
        origin,
        title: "Remove Remote".into(),
        text: format!("Remove the remote {name}? Branches seen on {} will no longer be listed.", facts.remote.fetch_address).into(),
        items: Vec::new(),
        note: None,
        labels: vec![(REMOVE_REMOTE_ANSWER, "Remove".into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}

/// What the question before deleting a remote branch names, and what a question that is answered must still find (GITBRANCH-053, GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeleteRemoteBranchFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The remote.
    pub(crate) remote: String,
    /// The branch on the server.
    pub(crate) branch: String,
}

impl DeleteRemoteBranchFacts {
    /// Returns the facts of deleting `branch` on `remote` in `snapshot`.
    pub(crate) fn new(snapshot: &RepositorySnapshot, remote: &str, branch: &str) -> Self {
        Self { top_folder: snapshot.top_folder.clone(), remote: remote.to_owned(), branch: branch.to_owned() }
    }
}

/// Returns the question before deleting a branch on a server (GITBRANCH-053).
pub(crate) fn delete_remote_branch_question(facts: &DeleteRemoteBranchFacts, origin: CommandOrigin) -> Question {
    Question {
        kind: DELETE_REMOTE_BRANCH_KIND,
        origin,
        title: "Delete Branch".into(),
        text: format!("Delete the branch {} on {}? This deletes it on the server.", facts.branch, facts.remote).into(),
        items: Vec::new(),
        note: Some("Commits that only this branch has are lost.".into()),
        labels: vec![(DELETE_REMOTE_BRANCH_ANSWER, "Delete Branch".into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}

/// Returns the question after a push to `branch` on `remote` was refused because the server's branch is ahead (GITREMOTE-042).
///
/// `is_force_push_allowed` says whether Force Push takes the place of Pull (GITREMOTE-042, GITREMOTE-043).
pub(crate) fn push_failed_question(remote: &str, branch: &str, is_force_push_allowed: bool, origin: CommandOrigin) -> Question {
    let mut labels: Vec<(&'static str, SharedString)> = vec![
        (PULL_THEN_PUSH_ANSWER, "Pull then Push".into()),
        if is_force_push_allowed { (FORCE_PUSH_ANSWER, "Force Push".into()) } else { (PULL_ANSWER, "Pull".into()) },
        (CANCEL_ANSWER, "Cancel".into()),
    ];
    if labels.len() > 4 {
        labels.truncate(4);
    }
    Question {
        kind: PUSH_FAILED_KIND,
        origin,
        title: "Git - Push failed".into(),
        text: format!(
            "The push to {remote} was refused because the branch {branch} on the server has commits that this branch does not have yet. Pull them first, then push again."
        )
        .into(),
        items: Vec::new(),
        note: Some("See the Output window for Git's message.".into()),
        labels,
    }
}
