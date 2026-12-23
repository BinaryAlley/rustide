//! The [`SearchedProjects`] type.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use rustide_host_protocol::TestProjectSelection;
use rustide_platform::PathSet;

/// The projects in which the host of a run finds the tests again before it runs some (TESTEXP-122), so that they need not be searched once more after it
/// (TESTEXP-010).
#[derive(Debug)]
pub(crate) enum SearchedProjects {
    /// Every test project of the solution.
    All,
    /// These projects, by the target framework that each is searched for.
    Some(HashMap<String, PathSet>),
}

impl SearchedProjects {
    /// Creates the projects that a request searches which names `projects`. This goes through them, so it belongs on a background thread.
    pub(crate) fn new(projects: Option<&[TestProjectSelection]>) -> Self {
        let Some(chosen) = projects else { return Self::All };
        let mut by_framework: HashMap<String, PathSet> = HashMap::new();
        for TestProjectSelection { project_path, target_framework, .. } in chosen {
            let framework = target_framework.clone().unwrap_or_default();
            by_framework.entry(framework).or_default().extend([PathBuf::from(project_path)]);
        }
        Self::Some(by_framework)
    }

    /// Returns whether the project at `path` is searched for each of its `target_frameworks`. When these are not known, one that is searched is enough.
    pub(crate) fn covers(&self, path: &Path, target_frameworks: &[String]) -> bool {
        match self {
            Self::All => true,
            Self::Some(by_framework) if target_frameworks.is_empty() => by_framework.values().any(|paths| paths.contains(path)),
            Self::Some(by_framework) => target_frameworks.iter().all(|framework| by_framework.get(framework).is_some_and(|paths| paths.contains(path))),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/searched_projects.rs"]
mod tests;
