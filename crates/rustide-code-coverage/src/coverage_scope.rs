//! The [`CoverageScope`] type.

use std::path::{Path, PathBuf};

use rustide_platform::{normalize_lexically, part_key};
use rustide_user_interface::{TestRunPlan, TestedProject};
use rustide_workspace::{ProjectState, SolutionSession};

/// The folder whose files are excluded at first, since tools write them (COVERAGE-061).
const EXCLUDED_FOLDER: &str = "Migrations";

/// What of a solution counts in a run (COVERAGE-060, COVERAGE-061).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CoverageScope {
    /// The parts of the paths of the folders that hold sources: that of the solution and those of its projects that lie elsewhere.
    folders: Vec<Vec<String>>,
    /// The names of the assemblies that the projects build.
    pub(crate) assemblies: Vec<String>,
    /// The test projects whose tests run.
    pub(crate) test_projects: Vec<PathBuf>,
}

impl CoverageScope {
    /// Returns what counts of the solution of `session` in the run `plan`.
    pub(crate) fn new(session: &SolutionSession, plan: &TestRunPlan) -> Self {
        let solution = session.solution();
        let mut scope = Self { folders: vec![parts_of(solution.folder())], ..Self::default() };
        let mut all_test_projects = Vec::new();
        for path in solution.project_paths() {
            let project = match session.project_state(&path) {
                Some(ProjectState::Loaded(project) | ProjectState::Outdated { project, .. }) => project,
                Some(ProjectState::Loading | ProjectState::Failed { .. } | ProjectState::Unloaded) | None => continue,
            };
            let folder = path.parent().map(parts_of).unwrap_or_default();
            if !folder.is_empty() && !scope.folders.iter().any(|known| folder.starts_with(known)) {
                scope.folders.push(folder);
            }
            if let Some(name) = project.assembly_name.as_ref().filter(|name| can_be_included(name)) {
                scope.assemblies.push(name.clone());
            }
            if project.is_test_project {
                all_test_projects.push(path);
            }
        }
        scope.assemblies.sort();
        scope.assemblies.dedup();
        scope.test_projects = match &plan.projects {
            Some(projects) => projects.iter().map(|TestedProject { path, .. }| path.clone()).collect(),
            None => all_test_projects,
        };
        scope.test_projects.sort();
        scope.test_projects.dedup();
        scope
    }

    /// Returns whether the source file at `path` counts: it lies in the folder of the solution or of one of its projects, and in no folder for migrations.
    pub(crate) fn has_source(&self, path: &Path) -> bool {
        if !path.is_absolute() {
            return false;
        }
        let parts = parts_of(path);
        let inside = self.folders.iter().filter_map(|folder| parts.strip_prefix(folder.as_slice()));
        // Of folders inside each other, the path is asked from the outermost one on.
        let longest = inside.max_by_key(|rest| rest.len());
        longest.is_some_and(|rest| {
            let folders = rest.split_last().map_or(rest, |(_, folders)| folders);
            !rest.is_empty() && !folders.iter().any(|folder| folder.eq_ignore_ascii_case(EXCLUDED_FOLDER))
        })
    }
}

/// Returns the parts of `path`, each in the form in which two of them are the same when they mean the same.
fn parts_of(path: &Path) -> Vec<String> {
    normalize_lexically(path).components().map(part_key).collect()
}

/// Returns whether the collector can be told to include the assembly `name`: it has no character that means something in the list of what is included.
fn can_be_included(name: &str) -> bool {
    !name.is_empty() && !name.contains(|character: char| character.is_control() || "[]*?,;/\\:\"<>|%".contains(character))
}

#[cfg(test)]
#[path = "../tests/unit/coverage_scope.rs"]
mod tests;
