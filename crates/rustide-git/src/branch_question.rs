//! The questions before deleting a branch (GITBRANCH-052) and before checking out a branch while commits on no branch would be lost (GITBRANCH-033),
//! with GITBASE-060, GITBASE-061, GITBASE-063 and GITBASE-084.

use std::path::PathBuf;

use gpui::{App, SharedString};
use rustide_commands::{CommandError, CommandId, CommandOrigin};
use rustide_user_interface::{DISCARD_UNSAVED_WORK, Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionService};

use crate::{BranchList, COMMIT, RepositorySnapshot, UniqueCommits};

/// The identifier of the question before deleting a branch (GITBRANCH-052).
pub(crate) const DELETE_BRANCH_KIND: &str = "git.delete-branch";

/// The identifier of the question before checking out a branch while commits on no branch would be lost (GITBRANCH-033).
pub(crate) const CHECKOUT_LEAVING_COMMITS_KIND: &str = "git.checkout-leaving-commits";

/// The answer that deletes the branch.
pub(crate) const DELETE_ANSWER: &str = "delete";

/// The answer that opens the New Branch dialog for the commits on no branch (GITBRANCH-033).
pub(crate) const NEW_BRANCH_ANSWER: &str = "new-branch";

/// The answer that checks out the branch and leaves the commits on no branch behind (GITBRANCH-033).
pub(crate) const CHECKOUT_LEAVING_ANSWER: &str = "checkout";

/// The answer that deletes nothing.
pub(crate) const CANCEL_ANSWER: &str = "cancel";

/// What the commands say while the branches have not been read yet.
pub(crate) const BRANCHES_STILL_READING: &str = "The branches are still being read. Try again when they are there.";

/// The answer that deletes the branch. For an agent it needs Commit (GITBASE-084, GITBASE-087).
const DELETE: QuestionAnswer = QuestionAnswer { id: DELETE_ANSWER, permissions: &[&COMMIT], is_default: false, is_way_out: false };

/// The default answer and the way out: deleting a branch always asks with Cancel as the default button (GITBRANCH-052, QUESTION-020, QUESTION-021).
const CANCEL: QuestionAnswer = QuestionAnswer { id: CANCEL_ANSWER, permissions: &[], is_default: true, is_way_out: true };

/// The question before deleting a branch, local or on a server (GITBRANCH-052, GITBRANCH-053).
const DELETE_BRANCH: QuestionKind = QuestionKind {
    id: DELETE_BRANCH_KIND,
    description: "Whether a branch is deleted, which removes its commits that are on no other branch of this repository and none on a server.",
    answers: &[DELETE, CANCEL],
    user_only: None,
};

/// The answer that opens the New Branch dialog for the commits on no branch; it changes nothing by itself (GITBRANCH-033).
const NEW_BRANCH: QuestionAnswer = QuestionAnswer { id: NEW_BRANCH_ANSWER, permissions: &[], is_default: false, is_way_out: false };

/// The answer that checks out the branch and leaves the commits on no branch behind. For an agent it needs Discard Unsaved Work (GITBASE-087).
const CHECKOUT_LEAVING: QuestionAnswer =
    QuestionAnswer { id: CHECKOUT_LEAVING_ANSWER, permissions: &[&DISCARD_UNSAVED_WORK], is_default: false, is_way_out: false };

/// The question before checking out a branch while commits that belong to no branch would be lost (GITBRANCH-033).
const CHECKOUT_LEAVING_COMMITS: QuestionKind = QuestionKind {
    id: CHECKOUT_LEAVING_COMMITS_KIND,
    description: "Whether a branch is checked out while commits that belong to no branch would be left behind, or a new branch is made for them first.",
    answers: &[NEW_BRANCH, CHECKOUT_LEAVING, CANCEL],
    user_only: None,
};

/// Registers the questions of this file.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is registered already.
pub(crate) fn register_branch_questions(app: &mut App) -> Result<(), CommandError> {
    [DELETE_BRANCH, CHECKOUT_LEAVING_COMMITS]
        .into_iter()
        .try_for_each(|kind| QuestionService::register(app, kind).map_err(|_| CommandError::DuplicateId { id: CommandId::new(kind.id) }))
}

/// The commits on no branch at the commit that is checked out (GITBRANCH-033).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NoBranchCount {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The commit that is checked out.
    pub(crate) commit: String,
    /// How many commits it has that are on no branch and no branch of the server.
    pub(crate) count: u64,
}

/// What the question before checking out a branch names, and what a question that was answered must find again (GITBRANCH-033, GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LeavingCommitsFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The commit that is checked out, which belongs to no branch.
    pub(crate) commit: String,
    /// The branch that would be checked out, as the user chose it.
    pub(crate) target: String,
    /// How many commits would be lost.
    pub(crate) count: u64,
}

/// Returns the question before checking out the branch of `facts` while commits on no branch would be lost (GITBRANCH-033).
pub(crate) fn checkout_leaving_commits_question(facts: &LeavingCommitsFacts, origin: CommandOrigin) -> Question {
    let text = if facts.count == 1 {
        format!(
            "There is 1 commit that belongs to no branch at the commit that is checked out. If you check out {}, it would be lost unless you make a new branch for it first.",
            facts.target
        )
    } else {
        format!(
            "There are {} commits that belong to no branch at the commit that is checked out. If you check out {}, they would be lost unless you make a new branch for them first.",
            facts.count, facts.target
        )
    };
    Question {
        kind: CHECKOUT_LEAVING_COMMITS_KIND,
        origin,
        title: "Checkout Branch".into(),
        text: text.into(),
        items: Vec::new(),
        note: None,
        labels: vec![(NEW_BRANCH_ANSWER, "New Branch...".into()), (CHECKOUT_LEAVING_ANSWER, "Checkout".into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}

/// What the question before deleting a branch names, and what a question that was answered must find again (GITBRANCH-052, GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeleteFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The branch that is deleted.
    pub(crate) branch: String,
    /// The whole id of the commit the branch points at.
    pub(crate) commit: String,
    /// The branch on the server that it follows, if any.
    pub(crate) follows: Option<String>,
    /// The commits that are on this branch only.
    pub(crate) unique: UniqueCommits,
}

impl DeleteFacts {
    /// Returns the facts about the local branch `branch` in `snapshot`, from the branches `listing`, or why it cannot be deleted.
    ///
    /// # Errors
    ///
    /// Returns why the branch cannot be deleted, in a sentence: the branches are still being read, there is no such branch, it is on a server only, or it
    /// is the current branch.
    pub(crate) fn of(snapshot: &RepositorySnapshot, listing: Option<&BranchList>, branch: &str) -> Result<Self, String> {
        let listing = listing.ok_or_else(|| BRANCHES_STILL_READING.to_owned())?;
        if listing.local_named(branch).is_none() {
            if listing.remote_named(branch).is_some() {
                return Err(format!("{branch} is a branch on a server. Branches on a server cannot be deleted yet."));
            }
            return Err(format!("There is no branch named {branch}."));
        }
        if snapshot.branch.as_deref() == Some(branch) {
            return Err("The current branch cannot be deleted.".to_owned());
        }
        let Some(found) = listing.local_named(branch) else {
            return Err(format!("There is no branch named {branch}."));
        };
        let unique = listing.unique_commits_of(branch).cloned().unwrap_or(UniqueCommits { count: 0, newest: Vec::new() });
        Ok(Self { top_folder: snapshot.top_folder.clone(), branch: branch.to_owned(), commit: found.commit_id.clone(), follows: found.follows.clone(), unique })
    }

    /// Returns the label of the button that deletes the branch: it says how many commits will be lost when any are (GITBRANCH-052).
    pub(crate) fn delete_label(&self) -> String {
        match self.unique.count {
            0 => "Delete Branch".to_owned(),
            1 => "Delete Branch and 1 Commit".to_owned(),
            count => format!("Delete Branch and {count} Commits"),
        }
    }
}

/// Returns the question before deleting the branch that `facts` name (GITBRANCH-052, GITBASE-061).
pub(crate) fn delete_question(facts: &DeleteFacts, origin: CommandOrigin) -> Question {
    let count = facts.unique.count;
    let branch = &facts.branch;
    let text = if count == 0 {
        format!("The branch {branch} will be deleted from this repository. No commit is lost, because all of them are on another branch or on the server.")
    } else if count == 1 {
        format!("The branch {branch} has 1 commit that is on no other branch here and none on the server. Deleting the branch loses it.")
    } else {
        format!("The branch {branch} has {count} commits that are on no other branch here and none on the server. Deleting the branch loses them.")
    };
    let note = match &facts.follows {
        Some(follows) => format!("Only the local branch is deleted. The branch {follows} on the server stays."),
        None => "Only the local branch is deleted.".to_owned(),
    };
    let items = facts.unique.newest.iter().map(|commit| QuestionItem::new(SharedString::from(commit.short_id())).with_detail(commit.message.clone())).collect();
    Question {
        kind: DELETE_BRANCH_KIND,
        origin,
        title: "Delete Branch".into(),
        text: text.into(),
        items,
        note: Some(note.into()),
        labels: vec![(DELETE_ANSWER, facts.delete_label().into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}

#[cfg(test)]
#[path = "../tests/unit/branch_question.rs"]
mod tests;
