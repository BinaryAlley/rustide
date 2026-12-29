//! The [`RunSelection`], [`ChosenTests`] and [`RunScope`] types.

use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use rustide_host_protocol::TestProjectSelection;

use crate::{TestState, searched_projects::SearchedProjects, test_place::TestPlace};

/// What names a test among all: its project, the framework and its identifier.
pub(crate) type TestName = (PathBuf, String, String);

/// What a command that runs tests says of the tests to run, before anybody has looked which tests those are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RunScope {
    /// All tests.
    All,
    /// The tests of the rows with these keys, a group's with all tests in it.
    Rows(Vec<u64>),
    /// The tests that are in this state.
    State(TestState),
    /// The tests and cases that have one of these fully qualified names.
    Names(Vec<String>),
    /// The tests of the project whose file is at this path, of every framework it is built for (SECTX-045).
    Project(PathBuf),
    /// The tests of an earlier run.
    Same(RunSelection),
    /// The tests at this place of a source file: those of the method around it, or else of its class, or else of its file (TESTEXP-031).
    Place(TestPlace),
}

/// Which tests a run covers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RunSelection {
    /// All tests of the solution, also those that are found only when the run finds the tests again.
    All,
    /// These tests.
    Tests(Vec<TestName>),
}

impl RunSelection {
    /// Returns whether the selection names no test at all.
    pub(crate) const fn is_empty(&self) -> bool {
        match self {
            Self::All => false,
            Self::Tests(names) => names.is_empty(),
        }
    }

    /// Returns the selection as a request to run tests names it: `None` for all tests, or the tests by project and framework (TESTEXP-122).
    pub(crate) fn to_projects(&self) -> Option<Vec<TestProjectSelection>> {
        let Self::Tests(names) = self else { return None };
        let mut projects: BTreeMap<(&PathBuf, &String), Vec<String>> = BTreeMap::new();
        for (project_path, target_framework, identifier) in names {
            projects.entry((project_path, target_framework)).or_default().push(identifier.clone());
        }
        let selections = projects.into_iter().map(|((project_path, target_framework), identifiers)| TestProjectSelection {
            project_path: project_path.to_string_lossy().into_owned(),
            target_framework: Some(target_framework.clone()),
            test_identifiers: Some(identifiers),
        });
        Some(selections.collect())
    }
}

/// The tests of a run as the background thread that chose them hands them over. They can be a hundred thousand, so the user interface thread passes them on and
/// never goes through them.
#[derive(Debug)]
pub(crate) struct ChosenTests {
    /// Which tests they are.
    pub(crate) selection: Arc<RunSelection>,
    /// The same as a request to run tests names them.
    pub(crate) projects: Option<Vec<TestProjectSelection>>,
    /// The projects that such a request has searched for tests.
    pub(crate) searched: SearchedProjects,
}

impl ChosenTests {
    /// Creates the tests of `selection`. This goes through them, so it belongs on a background thread.
    pub(crate) fn new(selection: RunSelection) -> Self {
        let projects = selection.to_projects();
        let searched = SearchedProjects::new(projects.as_deref());
        Self { selection: Arc::new(selection), projects, searched }
    }
}

#[cfg(test)]
#[path = "../tests/unit/run_selection.rs"]
mod tests;
