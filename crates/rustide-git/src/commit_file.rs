//! The [`CommitFile`] type: a file that a commit or a stash changes (GITHISTORY-091, GITSTASH-026).

use crate::{ChangeKind, RepositoryPath, changed_file::letter_of, changes_model::shown_on_one_line};

/// A file that a commit or a stash changes, with what happened to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitFile {
    /// The file's path.
    pub path: RepositoryPath,
    /// The path the file was renamed or copied from.
    pub old_path: Option<RepositoryPath>,
    /// What happened to it.
    pub kind: ChangeKind,
}

impl CommitFile {
    /// Returns the letter that stands for what happened to the file (GITSTASH-026).
    pub(crate) const fn letter(&self) -> &'static str {
        letter_of(self.kind)
    }

    /// Returns the words for what happened to the file, for its tooltip (GITSTASH-026).
    pub(crate) fn status_text(&self) -> String {
        let old_path = self.old_path.as_ref().map(|path| shown_on_one_line(&path.to_shown_text()));
        match self.kind {
            ChangeKind::Modified => "modified".to_owned(),
            ChangeKind::Added => "new".to_owned(),
            ChangeKind::Deleted => "deleted".to_owned(),
            ChangeKind::Renamed => old_path.map_or_else(|| "renamed".to_owned(), |old| format!("renamed from {old}")),
            ChangeKind::Copied => old_path.map_or_else(|| "new".to_owned(), |old| format!("new, copied from {old}")),
            ChangeKind::InConflict(_) => "conflict".to_owned(),
        }
    }
}
