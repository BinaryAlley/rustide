//! The [`SearchPlace`] type.

use std::path::{Path, PathBuf};

use rustide_platform::is_same_path;
use rustide_user_interface::FileAccess;

use crate::solution_files::{SolutionFile, SolutionFiles};

/// Which files a search looks at, worked out when it began.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SearchPlace {
    /// All of the solution.
    Solution,
    /// Those of the project with this file.
    Project(PathBuf),
    /// Only this one.
    Document(PathBuf),
    /// None, because no document is active that would say which.
    Nothing,
}

/// Which files somebody searches: where they look and what they may see (GOTOALL-007, GOTOALL-021).
#[derive(Debug, Clone)]
pub(crate) struct SearchReach {
    /// Where they look.
    pub(crate) place: SearchPlace,
    /// Which files they may use.
    pub(crate) access: FileAccess,
}

impl SearchReach {
    /// Returns whether the file at `path` is looked at, as far as its name tells. The disk is not asked.
    pub(crate) fn holds(&self, path: &Path, files: &SolutionFiles) -> bool {
        let is_in_place = match &self.place {
            SearchPlace::Solution => true,
            SearchPlace::Project(project) => files.get(path).is_some_and(|file| is_in_project(file, project)),
            SearchPlace::Document(document) => is_same_path(document, path),
            SearchPlace::Nothing => false,
        };
        is_in_place && self.access.check(path, None).is_ok()
    }

    /// Returns whether `file` is looked at, as [`Self::holds`] does without looking the file up.
    pub(crate) fn holds_file(&self, file: &SolutionFile) -> bool {
        let is_in_place = match &self.place {
            SearchPlace::Solution => true,
            SearchPlace::Project(project) => is_in_project(file, project),
            SearchPlace::Document(document) => is_same_path(document, &file.path),
            SearchPlace::Nothing => false,
        };
        is_in_place && self.access.check(&file.path, None).is_ok()
    }
}

/// Returns whether `file` belongs to the project whose file is at `project`.
fn is_in_project(file: &SolutionFile, project: &Path) -> bool {
    file.project.iter().chain(&file.further_projects).any(|named| named.path == project)
}
