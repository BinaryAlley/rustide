//! The [`HistoryCommit`] type and the other values that the Git Repository window's history is made of (GITHISTORY-030 to GITHISTORY-050).

use crate::compared_commits_read::REMOTE_BRANCHES;

/// The author or the committer of a commit (GITHISTORY-032, GITHISTORY-050).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitPerson {
    /// The name as the commit holds it.
    pub name: String,
    /// The e-mail address as the commit holds it.
    pub email: String,
}

/// What a label in the history stands for (GITHISTORY-033).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CommitLabelKind {
    /// A branch of this repository.
    LocalBranch,
    /// A branch last seen on the server.
    RemoteBranch,
    /// A tag.
    Tag,
}

impl CommitLabelKind {
    /// Returns the name that automation uses.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::LocalBranch => "local-branch",
            Self::RemoteBranch => "remote-branch",
            Self::Tag => "tag",
        }
    }

    /// Returns the first part of the label's tooltip, such as "Local Branch" (GITHISTORY-033).
    pub(crate) const fn tooltip_word(self) -> &'static str {
        match self {
            Self::LocalBranch => "Local Branch",
            Self::RemoteBranch => "Remote Branch",
            Self::Tag => "Tag",
        }
    }

    /// Returns the glyph that the label and the branch tree show for it (GITHISTORY-033).
    pub(crate) const fn icon(self) -> &'static str {
        match self {
            Self::LocalBranch => "branch",
            Self::RemoteBranch => "branch-remote",
            Self::Tag => "tag",
        }
    }
}

/// A branch or tag that points at a commit (GITHISTORY-033).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommitLabel {
    /// What it stands for.
    pub kind: CommitLabelKind,
    /// Its whole name, such as `feature/cart-total` or `origin/main`.
    pub name: String,
}

impl CommitLabel {
    /// Returns the tooltip of the label, which says what it is and its whole name, such as "Local Branch: main".
    pub(crate) fn tooltip(&self) -> String {
        format!("{}: {}", self.kind.tooltip_word(), self.name)
    }
}

/// One commit of the history (GITHISTORY-032).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryCommit {
    /// The whole id of the commit.
    pub id: String,
    /// The whole ids of its parents, the first parent first.
    pub parents: Vec<String>,
    /// The whole message of the commit.
    pub message: String,
    /// Its author.
    pub author: CommitPerson,
    /// Its committer.
    pub committer: CommitPerson,
    /// The author's date, as the operating system shows a short date and the time (GITHISTORY-036).
    pub author_date: String,
    /// The committer's date, in the same form.
    pub committer_date: String,
    /// Whether the commit is on no branch of the server that was fetched (GITHISTORY-032).
    pub is_outgoing: bool,
    /// Whether the commit is on a branch of the server that the shown branch does not have yet (GITHISTORY-032).
    pub is_incoming: bool,
}

impl HistoryCommit {
    /// Returns the first eight characters of the id, as the window shows it (GITCHANGES-020).
    pub fn short_id(&self) -> String {
        self.id.chars().take(8).collect()
    }

    /// Returns the first line of the message, which the commit's row shows.
    pub fn subject(&self) -> &str {
        self.message.lines().next().unwrap_or_default()
    }

    /// Returns whether the commit has more than one parent, which the history draws as a filled disc (GITHISTORY-034).
    pub fn is_merge(&self) -> bool {
        self.parents.len() > 1
    }

    /// Returns whether the committer differs from the author in person or date (GITHISTORY-050).
    pub fn has_other_committer(&self) -> bool {
        self.author != self.committer || self.author_date != self.committer_date
    }
}

/// What the whole names of the branches of this repository begin with.
pub(crate) const LOCAL_BRANCHES: &str = "refs/heads/";

/// What the whole names of the tags begin with.
pub(crate) const TAGS: &str = "refs/tags/";

/// A branch of this repository or of the server, as the branch tree and the state `git.branches` show it (GITHISTORY-011, GITBRANCH-071).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchInfo {
    /// Its name without `refs/heads/` or `refs/remotes/`, such as `feature/cart-total` or `origin/main`.
    pub name: String,
    /// Whether it is a branch of the server.
    pub is_remote: bool,
    /// Whether it is the branch that is checked out.
    pub is_current: bool,
    /// The whole id of the commit it points at.
    pub commit: String,
    /// The first line of that commit's message.
    pub subject: String,
    /// The name of that commit's author.
    pub author: String,
    /// That commit's author date, as the operating system shows it.
    pub date: String,
    /// The server branch it follows, such as `origin/main`, if it follows one.
    pub upstream: Option<String>,
    /// The commits the server does not have yet, where they are known (GITBRANCH-071).
    pub outgoing: Option<u64>,
    /// The commits it does not have yet that the server has, where they are known.
    pub incoming: Option<u64>,
}

impl BranchInfo {
    /// Returns the whole reference name that Git knows it by, such as `refs/heads/main`.
    pub fn ref_name(&self) -> String {
        format!("{}{}", if self.is_remote { REMOTE_BRANCHES } else { LOCAL_BRANCHES }, self.name)
    }

    /// Returns the remote's name and the branch's name below it, for a branch of the server.
    pub fn remote_and_branch(&self) -> Option<(&str, &str)> {
        if !self.is_remote {
            return None;
        }
        self.name.split_once('/')
    }
}

/// A tag of the repository (GITHISTORY-014, GITBRANCH-071).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagInfo {
    /// The tag's name without `refs/tags/`.
    pub name: String,
    /// The whole id of the commit it points at, with annotated tags peeled.
    pub commit: String,
    /// The first line of its message, empty for a tag without one.
    pub message: String,
}

/// What one read of the branches and tags gives (GITBRANCH-071, GITHISTORY-091).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RefsReading {
    /// The branches, local ones first and each group sorted by name without regard to case, then the branches of the server.
    pub branches: Vec<BranchInfo>,
    /// The tags, sorted by name without regard to case.
    pub tags: Vec<TagInfo>,
}

impl RefsReading {
    /// Returns the branch that `name` names: whole, such as `refs/remotes/origin/main`, or as the branch tree shows it. A branch of this repository can have
    /// the name that one of the server is shown with. The short name stands for the local one then, as in Git, and only its whole name names the other.
    pub fn branch(&self, name: &str) -> Option<&BranchInfo> {
        let whole = name.strip_prefix(LOCAL_BRANCHES).and_then(|short| self.local_branch(short));
        let whole = whole.or_else(|| name.strip_prefix(REMOTE_BRANCHES).and_then(|short| self.remote_branch(short)));
        whole.or_else(|| self.local_branch(name)).or_else(|| self.remote_branch(name))
    }

    /// Returns the branch of this repository that is shown as `name`.
    pub fn local_branch(&self, name: &str) -> Option<&BranchInfo> {
        self.branches.iter().find(|branch| !branch.is_remote && branch.name == name)
    }

    /// Returns the branch of the server that is shown as `name`, such as `origin/main`.
    pub fn remote_branch(&self, name: &str) -> Option<&BranchInfo> {
        self.branches.iter().find(|branch| branch.is_remote && branch.name == name)
    }

    /// Returns the name by which [`Self::branch`] finds `branch`: the short one, or the whole one when the short one is that of another branch.
    pub fn name_of(&self, branch: &BranchInfo) -> String {
        if self.branch(&branch.name).is_some_and(|found| found.is_remote == branch.is_remote) { branch.name.clone() } else { branch.ref_name() }
    }

    /// Returns the tag named `name`.
    pub fn tag(&self, name: &str) -> Option<&TagInfo> {
        self.tags.iter().find(|tag| tag.name == name)
    }

    /// Returns the branch that is checked out, if one is.
    pub fn current_branch(&self) -> Option<&BranchInfo> {
        self.branches.iter().find(|branch| branch.is_current)
    }
}

/// Which history is read and how much of it (GITHISTORY-037).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRequest {
    /// The references whose commits the history holds, such as `refs/heads/main` or a whole commit id, newest first.
    pub refs: Vec<String>,
    /// Whether merges show as single commits, without the line they merge (GITHISTORY-020).
    pub first_parent_only: bool,
    /// How many of the newest commits are skipped.
    pub skip: usize,
    /// How many commits at most are asked for.
    pub count: usize,
    /// The path below the repository's top folder whose commits alone are read, for a file's or folder's history (GITCHANGES-083).
    pub path: Option<crate::RepositoryPath>,
}

/// One page of the history (GITHISTORY-037).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoryReading {
    /// The commits, newest first, which are as many as were asked for or the rest.
    pub commits: Vec<HistoryCommit>,
    /// Whether the repository has more commits than this page and the ones before it hold.
    pub has_more: bool,
}

/// The commits that only one side of the server has, by whole id (GITHISTORY-032).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommitSets {
    /// The commits that the shown references have and no branch of the server has.
    pub outgoing: Vec<String>,
    /// The commits that branches of the server have and the shown references do not.
    pub incoming: Vec<String>,
}

impl CommitSets {
    /// Returns whether the commit `id` is outgoing.
    pub fn is_outgoing(&self, id: &str) -> bool {
        self.outgoing.iter().any(|commit| commit == id)
    }

    /// Returns whether the commit `id` is incoming.
    pub fn is_incoming(&self, id: &str) -> bool {
        self.incoming.iter().any(|commit| commit == id)
    }
}
