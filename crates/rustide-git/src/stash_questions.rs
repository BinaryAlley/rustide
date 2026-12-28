//! The questions before dropping stashes (GITSTASH-024), before merging and rebasing (GITBRANCH-060 to GITBRANCH-062), and before switching branches
//! with changes in the way (GITBRANCH-022, GITBRANCH-063).

use std::path::{Path, PathBuf};

use gpui::{App, SharedString};
use rustide_commands::{CommandError, CommandId, CommandOrigin};
use rustide_user_interface::{DISCARD_UNSAVED_WORK, Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionService};

use crate::{
    COMMIT, ChangeSection, RepositoryPath, RepositorySnapshot, Stash, SwitchKind,
    changes_questions::{CANCEL_ANSWER, absolute_folder, absolute_path},
    git_operation::shown_name,
};

/// The identifier of the question before dropping one stash (GITSTASH-024).
pub(crate) const DROP_STASH_KIND: &str = "git.drop-stash";

/// The identifier of the question before dropping all stashes (GITSTASH-024).
pub(crate) const DROP_ALL_STASHES_KIND: &str = "git.drop-all-stashes";

/// The identifier of the question before merging a branch (GITBRANCH-060).
pub(crate) const MERGE_BRANCH_KIND: &str = "git.merge-branch";

/// The identifier of the question before rebasing onto a branch (GITBRANCH-061, GITBRANCH-062).
pub(crate) const REBASE_ONTO_BRANCH_KIND: &str = "git.rebase-onto-branch";

/// The identifier of the question when checking out with changes in the way (GITBRANCH-022).
pub(crate) const CHECKOUT_WITH_CHANGES_KIND: &str = "git.checkout-with-changes";

/// The identifier of the question when rebasing with changes in the way (GITBRANCH-063).
pub(crate) const REBASE_WITH_CHANGES_KIND: &str = "git.rebase-with-changes";

/// The answer that drops the stash or all stashes.
pub(crate) const DROP_ANSWER: &str = "drop";

/// The answer that drops all stashes.
pub(crate) const DROP_ALL_ANSWER: &str = "drop-all";

/// The answer that merges.
pub(crate) const MERGE_ANSWER: &str = "merge";

/// The answer that rebases.
pub(crate) const REBASE_ANSWER: &str = "rebase";

/// The answer that stashes the changes and applies them again after switching.
pub(crate) const STASH_AND_REAPPLY_ANSWER: &str = "stash-reapply";

/// The answer that stashes the changes and leaves them in the stash.
pub(crate) const STASH_AND_LEAVE_ANSWER: &str = "stash-leave";

/// The answer that drops a stash. For an agent it needs Discard Unsaved Work (GITBASE-087).
const DROP: QuestionAnswer = QuestionAnswer { id: DROP_ANSWER, permissions: &[&DISCARD_UNSAVED_WORK], is_default: false, is_way_out: false };

/// The answer that drops all stashes. For an agent it needs Discard Unsaved Work (GITBASE-087).
const DROP_ALL: QuestionAnswer = QuestionAnswer { id: DROP_ALL_ANSWER, permissions: &[&DISCARD_UNSAVED_WORK], is_default: false, is_way_out: false };

/// The answer that merges. For an agent it needs Commit (GITBASE-087).
const MERGE: QuestionAnswer = QuestionAnswer { id: MERGE_ANSWER, permissions: &[&COMMIT], is_default: false, is_way_out: false };

/// The answer that rebases. For an agent it needs Commit (GITBASE-087).
const REBASE: QuestionAnswer = QuestionAnswer { id: REBASE_ANSWER, permissions: &[&COMMIT], is_default: false, is_way_out: false };

/// The answers of the checkout question: stashing changes on the way over to another branch needs Discard Unsaved Work for an agent (GITBASE-087).
const STASH_AND_REAPPLY: QuestionAnswer =
    QuestionAnswer { id: STASH_AND_REAPPLY_ANSWER, permissions: &[&DISCARD_UNSAVED_WORK], is_default: false, is_way_out: false };
/// The second answer of the checkout question.
const STASH_AND_LEAVE: QuestionAnswer =
    QuestionAnswer { id: STASH_AND_LEAVE_ANSWER, permissions: &[&DISCARD_UNSAVED_WORK], is_default: false, is_way_out: false };

/// The answers of the rebase question: what goes on rebases, which needs Commit for an agent (GITBASE-087).
const REBASE_STASH_AND_REAPPLY: QuestionAnswer = QuestionAnswer { id: STASH_AND_REAPPLY_ANSWER, permissions: &[&COMMIT], is_default: false, is_way_out: false };
/// The second answer of the rebase question.
const REBASE_STASH_AND_LEAVE: QuestionAnswer = QuestionAnswer { id: STASH_AND_LEAVE_ANSWER, permissions: &[&COMMIT], is_default: false, is_way_out: false };

/// The default answer and way out of these questions (QUESTION-020, QUESTION-021).
const CANCEL: QuestionAnswer = QuestionAnswer { id: CANCEL_ANSWER, permissions: &[], is_default: true, is_way_out: true };

/// The question before dropping one stash (GITSTASH-024).
const DROP_STASH: QuestionKind = QuestionKind {
    id: DROP_STASH_KIND,
    description: "Whether a stash is dropped, which removes it from the list of stashes.",
    answers: &[DROP, CANCEL],
    user_only: None,
};

/// The question before dropping all stashes (GITSTASH-024).
const DROP_ALL_STASHES: QuestionKind = QuestionKind {
    id: DROP_ALL_STASHES_KIND,
    description: "Whether all stashes are dropped, which removes them from the list of stashes.",
    answers: &[DROP_ALL, CANCEL],
    user_only: None,
};

/// The question before merging a branch (GITBRANCH-060).
const MERGE_BRANCH: QuestionKind =
    QuestionKind { id: MERGE_BRANCH_KIND, description: "Whether a branch is merged into the current one.", answers: &[MERGE, CANCEL], user_only: None };

/// The question before rebasing the current branch onto another (GITBRANCH-061, GITBRANCH-062).
const REBASE_ONTO_BRANCH: QuestionKind = QuestionKind {
    id: REBASE_ONTO_BRANCH_KIND,
    description: "Whether the current branch's own commits are put on top of another branch.",
    answers: &[REBASE, CANCEL],
    user_only: None,
};

/// The question when checking out with changes in the way (GITBRANCH-022).
const CHECKOUT_WITH_CHANGES: QuestionKind = QuestionKind {
    id: CHECKOUT_WITH_CHANGES_KIND,
    description: "Whether uncommitted changes are stashed to check out another branch, and whether they are applied again there.",
    answers: &[STASH_AND_REAPPLY, STASH_AND_LEAVE, CANCEL],
    user_only: None,
};

/// The question when rebasing with changes in the way (GITBRANCH-063).
const REBASE_WITH_CHANGES: QuestionKind = QuestionKind {
    id: REBASE_WITH_CHANGES_KIND,
    description: "Whether uncommitted changes are stashed to rebase onto another branch, and whether they are applied again there.",
    answers: &[REBASE_STASH_AND_REAPPLY, REBASE_STASH_AND_LEAVE, CANCEL],
    user_only: None,
};

/// Registers the questions of this file.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_stash_questions(app: &mut App) -> Result<(), CommandError> {
    [DROP_STASH, DROP_ALL_STASHES, MERGE_BRANCH, REBASE_ONTO_BRANCH, CHECKOUT_WITH_CHANGES, REBASE_WITH_CHANGES]
        .into_iter()
        .try_for_each(|kind| QuestionService::register(app, kind).map_err(|_| CommandError::DuplicateId { id: CommandId::new(kind.id) }))
}

/// What the question before dropping one stash names, and what a question that was answered must find again (GITBASE-063, GITSTASH-025).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DropFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The commit of the stash.
    pub(crate) stash: String,
}

/// What the question before dropping all stashes names, and what a question that was answered must find again (GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DropAllFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The commits of the stashes, newest first.
    pub(crate) stashes: Vec<String>,
}

/// What the question before a merge names, and what a question that was answered must still find (GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BranchQuestionFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The current branch.
    pub(crate) current: String,
    /// The commit that is checked out.
    pub(crate) commit: Option<String>,
    /// The branch that is merged or rebased onto, as the windows show it.
    pub(crate) branch: String,
}

impl BranchQuestionFacts {
    /// Returns the facts of merging or rebasing onto `branch` in `snapshot`, or `None` when no branch is checked out.
    pub(crate) fn of(snapshot: &RepositorySnapshot, branch: &str) -> Option<Self> {
        let branch = shown_name(branch).to_owned();
        Some(Self { top_folder: snapshot.top_folder.clone(), current: snapshot.branch.clone()?, commit: snapshot.commit.clone(), branch })
    }
}

/// Returns the question before dropping the stash of `facts` (GITSTASH-024).
pub(crate) fn drop_question(snapshot: &RepositorySnapshot, facts: &DropFacts, origin: CommandOrigin) -> Question {
    let stash = snapshot.stashes.iter().find(|stash| stash.id == facts.stash);
    let message = stash.map_or_else(|| "The stash".to_owned(), |stash| format!("The stash '{}'", stash.first_line()));
    let items = stash.map_or_else(Vec::new, |stash| vec![stash_item(stash)]);
    Question {
        kind: DROP_STASH_KIND,
        origin,
        title: "Drop Stash".into(),
        text: format!("{message} will be dropped.").into(),
        items,
        note: Some("An Undo in the message bar brings it back until the next operation.".into()),
        labels: vec![(DROP_ANSWER, "Drop".into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}

/// Returns the question before dropping the stashes of `facts` (GITSTASH-024).
pub(crate) fn drop_all_question(snapshot: &RepositorySnapshot, facts: &DropAllFacts, origin: CommandOrigin) -> Question {
    let count = facts.stashes.len();
    let text = if count == 1 {
        "The one stash will be dropped. This cannot be undone.".to_owned()
    } else {
        format!("All {count} stashes will be dropped. This cannot be undone.")
    };
    let items = facts.stashes.iter().filter_map(|id| snapshot.stashes.iter().find(|stash| stash.id == *id)).map(stash_item).collect();
    Question {
        kind: DROP_ALL_STASHES_KIND,
        origin,
        title: "Drop All Stashes".into(),
        text: text.into(),
        items,
        note: None,
        labels: vec![(DROP_ALL_ANSWER, "Drop All".into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}

/// Returns the item that names `stash` in a question.
fn stash_item(stash: &Stash) -> QuestionItem {
    let detail = if stash.branch.is_empty() { stash.date.clone() } else { format!("{} · {}", stash.branch, stash.date) };
    QuestionItem::new(SharedString::from(stash.first_line().to_owned())).with_detail(detail)
}

/// Returns the question before merging `branch` into the current branch (GITBRANCH-060).
pub(crate) fn merge_question(facts: &BranchQuestionFacts, origin: CommandOrigin) -> Question {
    Question {
        kind: MERGE_BRANCH_KIND,
        origin,
        title: "Merge branches".into(),
        text: format!("Merge '{}' into '{}'.", facts.branch, facts.current).into(),
        items: Vec::new(),
        note: None,
        labels: vec![(MERGE_ANSWER, "Merge".into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}

/// Returns the question before rebasing the current branch onto `branch` (GITBRANCH-061, GITBRANCH-062).
pub(crate) fn rebase_question(snapshot: &RepositorySnapshot, facts: &BranchQuestionFacts, origin: CommandOrigin) -> Question {
    let server_note = if snapshot.is_last_commit_on_server() {
        format!(
            " Some commits of '{}' are already on the server: they will be replaced by new ones, and others may still have the old ones. Pushing the branch then needs force.",
            facts.current
        )
    } else {
        String::new()
    };
    let text = format!("Rebase '{}' onto '{}'.{server_note}", facts.current, facts.branch);
    Question {
        kind: REBASE_ONTO_BRANCH_KIND,
        origin,
        title: "Rebase Current Branch".into(),
        text: text.into(),
        items: Vec::new(),
        note: None,
        labels: vec![(REBASE_ANSWER, "Rebase".into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}

/// What the question when switching with changes in the way names, and what it must find again when answered (GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SwitchFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The branch to check out or rebase onto, as the windows show it.
    pub(crate) branch: String,
    /// Which of the two is in the way.
    pub(crate) kind: SwitchKind,
    /// The current branch, for a rebase.
    pub(crate) current: Option<String>,
    /// The files with uncommitted changes, sorted.
    pub(crate) files: Vec<RepositoryPath>,
}

impl SwitchFacts {
    /// Returns the facts of switching to `branch` in `snapshot`.
    pub(crate) fn of(snapshot: &RepositorySnapshot, branch: &str, kind: SwitchKind) -> Self {
        let mut files: Vec<RepositoryPath> = snapshot
            .files
            .iter()
            .filter(|file| matches!(file.section, ChangeSection::Changes | ChangeSection::Staged | ChangeSection::Unmerged))
            .map(|file| file.path.clone())
            .collect();
        files.sort_unstable();
        files.dedup();
        Self { top_folder: snapshot.top_folder.clone(), branch: shown_name(branch).to_owned(), kind, current: snapshot.branch.clone(), files }
    }
}

/// Returns the question when checking out or rebasing meets uncommitted changes (GITBRANCH-022, GITBRANCH-063).
pub(crate) fn switch_question(snapshot: &RepositorySnapshot, facts: &SwitchFacts, origin: CommandOrigin) -> Question {
    let (kind, title, text) = match facts.kind {
        SwitchKind::Checkout => (
            CHECKOUT_WITH_CHANGES_KIND,
            format!("Checkout '{}'", facts.branch),
            format!("Your uncommitted changes are in the way of checking out '{}'.", facts.branch),
        ),
        SwitchKind::Rebase => {
            let current = facts.current.as_deref().unwrap_or("the current branch");
            (
                REBASE_WITH_CHANGES_KIND,
                format!("Rebase onto '{}'", facts.branch),
                format!("Your uncommitted changes are in the way of rebasing '{current}' onto '{}'.", facts.branch),
            )
        }
    };
    let items = facts.files.iter().map(|path| file_item(&snapshot.top_folder, path)).collect();
    Question {
        kind,
        origin,
        title: title.into(),
        text: text.into(),
        items,
        note: Some("Stash and Reapply puts the changes back after the switch; Stash and Leave keeps them in a stash.".into()),
        labels: vec![
            (STASH_AND_REAPPLY_ANSWER, "Stash and Reapply".into()),
            (STASH_AND_LEAVE_ANSWER, "Stash and Leave".into()),
            (CANCEL_ANSWER, "Cancel".into()),
        ],
    }
}

/// Returns the item that names the file at `path` in a question.
fn file_item(top_folder: &Path, path: &RepositoryPath) -> QuestionItem {
    let shown = path.to_shown_text();
    let name = shown.rsplit('/').next().unwrap_or(&shown).to_owned();
    let item = QuestionItem::new(SharedString::from(name)).with_path(absolute_path(top_folder, path));
    match absolute_folder(top_folder, path) {
        Some(folder) => item.with_detail(folder),
        None => item,
    }
}
