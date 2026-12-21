//! The question before deleting a branch (GITBRANCH-052, GITBASE-060, GITBASE-061, GITBASE-063, GITBASE-084).

use std::path::PathBuf;

use gpui::{App, SharedString};
use rustide_commands::{CommandError, CommandId, CommandOrigin};
use rustide_user_interface::{Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionService};

use crate::{BranchList, COMMIT, RepositorySnapshot, UniqueCommits};

/// The identifier of the question before deleting a branch (GITBRANCH-052).
pub(crate) const DELETE_BRANCH_KIND: &str = "git.delete-branch";

/// The answer that deletes the branch.
pub(crate) const DELETE_ANSWER: &str = "delete";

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

/// Registers the question before deleting a branch.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is registered already.
pub(crate) fn register_branch_questions(app: &mut App) -> Result<(), CommandError> {
    QuestionService::register(app, DELETE_BRANCH).map_err(|_| CommandError::DuplicateId { id: CommandId::new(DELETE_BRANCH_KIND) })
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
