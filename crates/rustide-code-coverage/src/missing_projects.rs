//! The [`MissingProjects`] type.

use std::path::{Path, PathBuf};

use rustide_host_protocol::{TestOutputSeverity, TestsCollectedNotification};
use rustide_platform::PathMap;

/// The test projects of a run for which the collector left no file, by what that means (COVERAGE-060).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MissingProjects {
    /// Those in which the collector took part without any complaint: all their code is left out of coverage, so nothing went wrong.
    pub(crate) without_code: Vec<PathBuf>,
    /// The others, which gave no coverage although they could have.
    pub(crate) failed: Vec<PathBuf>,
}

impl MissingProjects {
    /// Returns those of `test_projects` for which `collected` names no file.
    pub(crate) fn new(test_projects: &[PathBuf], collected: &[TestsCollectedNotification]) -> Self {
        // Whether anything went wrong in a project, for those without files.
        let mut complaints: PathMap<bool> = PathMap::default();
        let mut with_files = PathMap::default();
        for left in collected {
            let path = Path::new(&left.project_path);
            if !left.file_paths.is_empty() {
                with_files.insert(path, ());
            }
            let has_complaint = left.messages.iter().any(|message| match message.severity {
                TestOutputSeverity::Information => false,
                TestOutputSeverity::Warning | TestOutputSeverity::Error => true,
            });
            let known = complaints.get(path).copied().unwrap_or(false);
            complaints.insert(path, known || has_complaint);
        }
        let missing = test_projects.iter().filter(|path| !with_files.contains(path)).cloned();
        let (without_code, failed) = missing.partition(|path| complaints.get(path) == Some(&false));
        Self { without_code, failed }
    }
}

#[cfg(test)]
#[path = "../tests/unit/missing_projects.rs"]
mod tests;
