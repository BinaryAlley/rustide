//! The [`BranchesData`] type: the list of branches as it was last read, and how far its reading is (GITBRANCH-071, GITBRANCH-072).

use rustide_user_interface::StatePart;
use serde_json::{Value, json};

use crate::{Branch, BranchList, GitMessage, RepositorySnapshot};

/// The branches of the repository as they were last read, with the state of reading them.
#[derive(Debug, Default)]
pub(crate) struct BranchesData {
    /// The branches as they were last read, or `None` before the first read arrived.
    pub(crate) listing: Option<BranchList>,
    /// Whether a read of the branches runs now.
    pub(crate) is_reading: bool,
    /// Whether another read is wanted once the running one ends, because something changed meanwhile.
    pub(crate) is_refresh_wanted: bool,
    /// Whether the branch list was asked for since the solution was opened, so that it is read again after each change of the repository
    /// (GITBRANCH-072).
    pub(crate) is_loaded: bool,
    /// What Git said when the branches could not be read.
    pub(crate) problem: Option<GitMessage>,
    /// Grows with each list that arrives, so that a view can tell a new list from the one before.
    pub(crate) generation: u64,
}

impl BranchesData {
    /// Returns the branches that are there, or an empty slice before the first read.
    pub(crate) fn branches(&self) -> &[Branch] {
        self.listing.as_ref().map_or(&[], |list| list.branches.as_slice())
    }

    /// Returns the list of branches that is there, if the first read arrived.
    pub(crate) const fn listing(&self) -> Option<&BranchList> {
        self.listing.as_ref()
    }

    /// Takes over `listing` as the branches that are there, with the next generation.
    pub(crate) fn take_listing(&mut self, listing: BranchList) {
        self.listing = Some(listing);
        self.problem = None;
        self.generation = self.generation.wrapping_add(1);
    }

    /// Forgets the branches, as when another solution is opened or the repository cannot be read.
    pub(crate) fn clear(&mut self) {
        self.listing = None;
        self.problem = None;
        self.is_reading = false;
        self.is_refresh_wanted = false;
        self.is_loaded = false;
        self.generation = self.generation.wrapping_add(1);
    }

    /// Returns the part `part` of the list of the state `git.branches` (GITBRANCH-071): all local branches and then all remote ones, by name, whatever the
    /// filter, each with its name, its kind, whether it is the current branch, its commit's id, date, author and first message line, the branch it follows
    /// and its outgoing and incoming commits where they are known.
    pub(crate) fn branches_json(&self, snapshot: Option<&RepositorySnapshot>, part: StatePart) -> Value {
        let branches = self.branches();
        let start = part.start();
        let listed: Vec<Value> = branches.iter().skip(start).take(part.count()).map(|branch| branch_json(branch, snapshot)).collect();
        json!({
            "branchCount": branches.len(),
            "firstBranch": start,
            "branches": listed,
        })
    }
}

/// Returns `branch` as the state `git.branches` shows it, with what the current snapshot adds about the current branch (GITBRANCH-071).
fn branch_json(branch: &Branch, snapshot: Option<&RepositorySnapshot>) -> Value {
    let is_current = !branch.is_remote && snapshot.and_then(|ready| ready.branch.as_deref()) == Some(branch.name.as_str());
    let counts = snapshot.and_then(|ready| ready.commit_counts);
    let (outgoing, incoming) = if is_current && branch.follows.is_none() {
        counts.map_or((branch.outgoing, branch.incoming), |counts| (Some(counts.outgoing), Some(counts.incoming)))
    } else {
        (branch.outgoing, branch.incoming)
    };
    json!({
        "name": branch.name,
        "isRemote": branch.is_remote,
        "isCurrent": is_current,
        "commitId": branch.commit_id,
        "date": branch.date,
        "author": branch.author,
        "message": branch.message,
        "follows": branch.follows,
        "outgoing": outgoing,
        "incoming": incoming,
    })
}

#[cfg(test)]
#[path = "../tests/unit/branches_data.rs"]
mod tests;
