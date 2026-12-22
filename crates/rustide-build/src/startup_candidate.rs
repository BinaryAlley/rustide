//! The [`StartupCandidate`] type: a project that may be the startup item, with which of them can be started and which Start starts (STARTBAR-010 to
//! STARTBAR-014).

use std::path::{Path, PathBuf};

use rustide_platform::is_same_path;

/// A project of the open solution, as the startup item knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StartupCandidate {
    /// The project file's absolute path.
    pub path: PathBuf,
    /// The project's name in the solution.
    pub name: String,
    /// The name as lists show it: with the project's folder in parentheses when two projects share the name (STARTBAR-011).
    pub label: String,
    /// Whether Start can start the project, as far as it is known: a project that is still being loaded cannot (STARTBAR-014).
    pub can_be_started: bool,
}

/// Returns the rows of the startup item's list: those of `candidates` that can be started, in alphabetical order (STARTBAR-011).
pub(crate) fn startup_items(candidates: &[StartupCandidate]) -> Vec<&StartupCandidate> {
    let mut items: Vec<&StartupCandidate> = candidates.iter().filter(|candidate| candidate.can_be_started).collect();
    items.sort_by_cached_key(|item| (item.label.to_lowercase(), item.label.clone()));
    items
}

/// Returns the startup project among `candidates`, the projects in the order of the solution file: the `chosen` one when the solution has it, otherwise
/// the first that can be started (STARTBAR-014).
pub(crate) fn startup_project<'candidates>(chosen: Option<&Path>, candidates: &'candidates [StartupCandidate]) -> Option<&'candidates StartupCandidate> {
    chosen
        .and_then(|path| candidates.iter().find(|candidate| is_same_path(&candidate.path, path)))
        .or_else(|| candidates.iter().find(|candidate| candidate.can_be_started))
}

#[cfg(test)]
#[path = "../tests/unit/startup_candidate.rs"]
mod tests;
