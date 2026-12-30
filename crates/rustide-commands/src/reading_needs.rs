//! The [`ReadingNeeds`] type.

use std::path::{Path, PathBuf};

use crate::AgentPermission;

/// What an AI agent needs before it is given something to read: permissions, all of them, and the use of the files that it tells something of (NUGET-100). What
/// was taken from a file in a folder that is closed to agents no permission opens (MCPOPTIONS-054). Without any of these, everybody may read it.
///
/// What is made of several things that are kept from agents needs what all of them do ([`Self::and`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReadingNeeds {
    /// The permissions, sorted by their names, each once.
    permissions: Vec<&'static AgentPermission>,
    /// The files that the agent has to be allowed to use, sorted, each once.
    files: Vec<PathBuf>,
    /// Whether some of it was taken from a file in a folder that is closed to agents.
    is_of_closed_file: bool,
    /// Whether some of it was taken from a text in which agents cannot search, such as that of a comparison.
    is_of_closed_search: bool,
}

impl ReadingNeeds {
    /// Returns the needs of what was taken from a file in a folder that is closed to agents: no agent may read it, whatever is switched on.
    pub const fn of_closed_file() -> Self {
        Self { permissions: Vec::new(), files: Vec::new(), is_of_closed_file: true, is_of_closed_search: false }
    }

    /// Returns the needs of what was searched for or found in a text in which agents cannot search, such as that of a comparison (COMPARE-105): no agent may
    /// read it, whatever is switched on.
    pub const fn of_closed_search() -> Self {
        Self { permissions: Vec::new(), files: Vec::new(), is_of_closed_file: false, is_of_closed_search: true }
    }

    /// Returns the needs of what tells something of `files`, such as the packages of a project: an agent reads it when it may use every one of them. The files
    /// themselves are told to nobody.
    pub fn of_files(files: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut files: Vec<PathBuf> = files.into_iter().collect();
        files.sort_unstable();
        files.dedup();
        Self { files, ..Self::default() }
    }

    /// Returns whether everybody may read it.
    pub const fn is_empty(&self) -> bool {
        self.permissions.is_empty() && self.files.is_empty() && !self.is_of_closed_file && !self.is_of_closed_search
    }

    /// Returns whether some of it was taken from a file in a folder that is closed to agents, so that no agent may read it.
    pub const fn is_of_closed_file(&self) -> bool {
        self.is_of_closed_file
    }

    /// Returns whether some of it was taken from a text in which agents cannot search, so that no agent may read it.
    pub const fn is_of_closed_search(&self) -> bool {
        self.is_of_closed_search
    }

    /// Returns the permissions, sorted by their names.
    pub fn permissions(&self) -> impl Iterator<Item = &'static AgentPermission> {
        self.permissions.iter().copied()
    }

    /// Returns the files that the agent has to be allowed to use, sorted.
    pub fn files(&self) -> impl Iterator<Item = &Path> {
        self.files.iter().map(PathBuf::as_path)
    }

    /// Returns these needs and `others` together.
    #[must_use]
    pub fn and(mut self, others: impl Into<Self>) -> Self {
        let added = others.into();
        self.is_of_closed_file |= added.is_of_closed_file;
        self.is_of_closed_search |= added.is_of_closed_search;
        self.permissions.extend(added.permissions);
        self.permissions.sort_by_key(|permission| permission.name);
        self.permissions.dedup();
        self.files.extend(added.files);
        self.files.sort_unstable();
        self.files.dedup();
        self
    }
}

impl From<Option<&'static AgentPermission>> for ReadingNeeds {
    fn from(permission: Option<&'static AgentPermission>) -> Self {
        Self { permissions: permission.into_iter().collect(), ..Self::default() }
    }
}

impl From<&Self> for ReadingNeeds {
    fn from(needs: &Self) -> Self {
        needs.clone()
    }
}

#[cfg(test)]
#[path = "../tests/unit/reading_needs.rs"]
mod tests;
