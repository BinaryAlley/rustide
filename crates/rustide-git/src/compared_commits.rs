//! The [`ComparedCommits`] type and what is asked for to get it: two commits or two branches with the files in which they differ (COMPARE-073, COMPARE-074).

use crate::{CommitFile, HistoryCommit, changes_model::shown_on_one_line, changes_window::short_id, compared_commits_read::REMOTE_BRANCHES};

/// Which text two branches are compared with (COMPARE-074).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComparedWay {
    /// The commit that both have in common, so that only what the second one changed shows.
    SinceParted,
    /// The first branch itself, so that what only that one has shows as removed.
    Direct,
}

impl ComparedWay {
    /// Returns the way that commands and the state call `name`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        [Self::SinceParted, Self::Direct].into_iter().find(|way| way.name() == name)
    }

    /// Returns what commands and the state call it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::SinceParted => "sinceParted",
            Self::Direct => "direct",
        }
    }
}

/// What is to be compared, by the names that somebody gave. They are looked up before anything else is done with them (COMPARE-106).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComparedNames {
    /// Two branches.
    Branches {
        /// The branch at the left.
        base: String,
        /// The branch at the right.
        compare: String,
        /// What the second one is compared with.
        way: ComparedWay,
    },
    /// Two commits by their ids, whole or shortened, in any order.
    Commits([String; 2]),
}

impl ComparedNames {
    /// Returns what a title calls both until they were read: the names of the branches, or the short ids of the commits.
    pub(crate) fn shown(&self) -> [String; 2] {
        match self {
            Self::Branches { base, compare, .. } => [base, compare].map(|name| name.strip_prefix(REMOTE_BRANCHES).unwrap_or(name).to_owned()),
            Self::Commits(ids) => ids.each_ref().map(|id| short_id(id)),
        }
    }

    /// Returns the title of the tab that compares both, which are called `base` and `compare` in it (COMPARE-073), as it is shown (GITBASE-090).
    pub(crate) fn title(&self, [base, compare]: &[String; 2]) -> String {
        let kind = match self {
            Self::Branches { .. } => "Branches",
            Self::Commits(_) => "Commits",
        };
        shown_on_one_line(&format!("Comparing {kind} - {base} with {compare}"))
    }
}

/// One of the two that are compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparedEnd {
    /// The whole name of the branch, such as `refs/heads/main`, or `None` for a commit.
    pub reference: Option<String>,
    /// The commit, which for a branch is its newest one.
    pub commit: HistoryCommit,
}

impl ComparedEnd {
    /// Returns the name of the branch as people know it, or `None` for a commit.
    pub fn branch_name(&self) -> Option<&str> {
        let reference = self.reference.as_deref()?;
        reference.strip_prefix("refs/heads/").or_else(|| reference.strip_prefix("refs/remotes/"))
    }

    /// Returns what the title calls it: the name of the branch, or the short id of the commit.
    pub fn title(&self) -> String {
        self.branch_name().map_or_else(|| self.commit.short_id(), str::to_owned)
    }
}

/// Two commits or two branches, with the files in which they differ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparedCommits {
    /// The one at the left.
    pub base: ComparedEnd,
    /// The one at the right.
    pub compare: ComparedEnd,
    /// The whole id of the commit that both have in common, if there is one and it was looked for.
    pub merge_base: Option<String>,
    /// Which text is at the left.
    pub way: ComparedWay,
    /// The files that differ, sorted by path.
    pub files: Vec<CommitFile>,
}

impl ComparedCommits {
    /// Returns the whole id of the commit whose texts are at the left.
    pub fn left_commit(&self) -> &str {
        match self.way {
            ComparedWay::SinceParted => self.merge_base.as_deref().unwrap_or(&self.base.commit.id),
            ComparedWay::Direct => &self.base.commit.id,
        }
    }
}
