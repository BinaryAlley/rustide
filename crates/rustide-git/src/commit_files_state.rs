//! The [`CommitFilesState`] type: the files of one commit or stash that `git.commit-files` read (GITHISTORY-091, GITSTASH-026).

use std::sync::Arc;

use gpui::App;
use rustide_user_interface::{FileAccess, StatePart};
use serde_json::{Value, json};

use crate::{CommitFile, RepositoryPath};

/// What is said of a commit whose files could not be read, before the reason.
const UNREADABLE_FILES: &str = "The files of the commit could not be read.";

/// The files of the commit or stash that was read last, and whether a read is running.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct CommitFilesState {
    /// The commit whose files these are or will be.
    pub(crate) commit: Option<String>,
    /// The files, sorted by path.
    pub(crate) files: Arc<[CommitFile]>,
    /// Whether they are being read.
    pub(crate) is_loading: bool,
    /// What failed when they could not be read.
    pub(crate) problem: Option<String>,
    /// The number of the last answer, which grows when the files changed.
    pub(crate) state_number: u64,
}

impl CommitFilesState {
    /// Returns the part `part` of the state `git.commit-files` for whoever reads it now (GITHISTORY-091).
    pub(crate) fn to_json(&self, part: StatePart, app: &App) -> Value {
        let files = part.read_items(self.files.iter().skip(part.start()).map(|file| {
            json!({
                "path": file.path.to_text(),
                "letter": file.letter(),
                "oldPath": file.old_path.as_ref().map(RepositoryPath::to_text),
            })
        }));
        json!({
            "commit": self.commit,
            "isLoading": self.is_loading,
            "problem": told_problem(self.problem.as_deref(), app),
            "stateNumber": self.state_number,
            "fileCount": self.files.len(),
            "firstFile": part.start(),
            "files": files,
        })
    }
}

/// Returns `files` sorted by path, as the state has them. For thousands of files this takes a while, so it belongs on a background thread.
pub(crate) fn sorted_by_path(mut files: Vec<CommitFile>) -> Arc<[CommitFile]> {
    files.sort_by(|one, other| one.path.cmp(&other.path));
    files.into()
}

/// Returns what is said when the files of a commit could not be read, with the `reason`.
pub(crate) fn unreadable_files(reason: &str) -> String {
    format!("{UNREADABLE_FILES} {reason}")
}

/// Returns what whoever reads a state now is told of `problem`, which says why the files of a commit could not be read. The reason can hold paths, so an agent
/// does not get it (COMPARE-105).
pub(crate) fn told_problem<'problem>(problem: Option<&'problem str>, app: &App) -> Option<&'problem str> {
    told_reason(problem, UNREADABLE_FILES, app)
}

/// Returns what whoever reads a state now is told of `problem`, the reason why Git could not do something. It can hold paths, so an agent reads `for_agents` in
/// its place, which only says that it failed (GITBASE-104).
pub(crate) fn told_reason<'problem>(problem: Option<&'problem str>, for_agents: &'static str, app: &App) -> Option<&'problem str> {
    if FileAccess::now(app).is_unrestricted() { problem } else { problem.map(|_| for_agents) }
}
