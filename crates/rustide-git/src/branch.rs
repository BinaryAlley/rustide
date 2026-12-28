//! The [`Branch`] type.

use std::cmp::Ordering;

use crate::{compared_commits_read::REMOTE_BRANCHES, history_types::LOCAL_BRANCHES};

/// A local branch or a branch last seen on a server (GITBRANCH-003, GITBRANCH-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    /// Its name as the picker shows it: `feature/cart-total` for a local branch, `origin/main` for one on a server.
    pub name: String,
    /// Whether it is a branch last seen on a server.
    pub is_remote: bool,
    /// The whole id of its last commit.
    pub commit_id: String,
    /// The date of its last commit, as Git prints it in the ISO 8601 form.
    pub date: String,
    /// The author of its last commit, with the e-mail address when there is one.
    pub author: String,
    /// The first line of the message of its last commit.
    pub message: String,
    /// The branch on the server that it follows, as the picker shows it, when it follows one that is still there.
    pub follows: Option<String>,
    /// The commits it has that the server does not have, where they are known.
    pub outgoing: Option<u64>,
    /// The commits on the server that it does not have yet, where they are known.
    pub incoming: Option<u64>,
}

/// A commit as the question before deleting a branch names it (GITBRANCH-052).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchCommit {
    /// The whole id of the commit.
    pub id: String,
    /// The first line of its message.
    pub message: String,
}

impl BranchCommit {
    /// Returns the short id that the question shows, of eight characters (GITBAR-005).
    pub(crate) fn short_id(&self) -> String {
        self.id.chars().take(8).collect()
    }
}

/// The commits that are on one branch only, on no other branch of the repository and none on a server (GITBRANCH-052).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UniqueCommits {
    /// How many there are.
    pub count: usize,
    /// At most the newest five, newest first.
    pub newest: Vec<BranchCommit>,
}

impl Branch {
    /// Returns its whole name, such as `refs/heads/main`, which no other branch has (GITBRANCH-073).
    pub(crate) fn ref_name(&self) -> String {
        format!("{}{}", if self.is_remote { REMOTE_BRANCHES } else { LOCAL_BRANCHES }, self.name)
    }

    /// Returns the name of the branch without the name of its remote, when it is a remote branch: `main` for `origin/main`, and for `origin/feature/x` it is
    /// `feature/x`.
    pub(crate) fn local_name_of_remote(&self) -> Option<&str> {
        self.is_remote.then(|| self.name.split_once('/').map_or(self.name.as_str(), |(_, rest)| rest))
    }

    /// Returns the tooltip of its row: the whole name, the whole id of the last commit, its author and its date, an empty line and the commit's message
    /// (GITBRANCH-004).
    pub(crate) fn tooltip(&self) -> String {
        format!("{}\n{}\n{}\n{}\n\n{}", self.name, self.commit_id, self.author, self.date, self.message)
    }

    /// Returns whether its name contains every word of `filter`, without regard to case, in any order (GITBRANCH-008). An empty filter matches every
    /// branch.
    pub(crate) fn matches_filter(&self, filter: &str) -> bool {
        filter.split_whitespace().all(|word| {
            if self.name.is_ascii() && word.is_ascii() {
                let (name, word) = (self.name.as_bytes(), word.as_bytes());
                word.is_empty() || name.windows(word.len()).any(|part| part.eq_ignore_ascii_case(word))
            } else {
                self.name.to_lowercase().contains(&word.to_lowercase())
            }
        })
    }
}

/// Returns the positions in `branches` of those of one kind whose names contain every word of `filter`, in their order (GITBRANCH-008).
pub(crate) fn visible_branches(branches: &[Branch], is_remote: bool, filter: &str) -> Vec<usize> {
    branches.iter().enumerate().filter(|(_, branch)| branch.is_remote == is_remote && branch.matches_filter(filter)).map(|(index, _)| index).collect()
}

/// Returns whether `one` comes before `other` by name without regard to case, and by its exact letters when they differ only in case (GITBRANCH-005).
pub(crate) fn compare_names(one: &str, other: &str) -> Ordering {
    let lower_one = one.chars().flat_map(char::to_lowercase);
    let lower_other = other.chars().flat_map(char::to_lowercase);
    lowered_cmp(lower_one, lower_other).then_with(|| one.cmp(other))
}

/// Compares two iterators of characters that are already lowercase.
fn lowered_cmp(one: impl Iterator<Item = char>, other: impl Iterator<Item = char>) -> Ordering {
    let mut one = one;
    let mut other = other;
    loop {
        match (one.next(), other.next()) {
            (Some(first), Some(second)) if first == second => {}
            (Some(first), Some(second)) => return first.cmp(&second),
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => return Ordering::Equal,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/branch.rs"]
mod tests;
