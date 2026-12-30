//! Unit tests for [`BuildJob`].

use std::path::{Path, PathBuf};

use rustide_host_protocol::BuildTask;

use crate::build_job::BuildJob;

/// Covers BUILD-045: a project that a chosen one needs is only built, and in a job for the whole solution every project was chosen.
#[test]
fn task_for_when_the_project_was_not_asked_for_should_be_to_build() {
    // Arrange
    let of_one = BuildJob::of_projects(BuildTask::Rebuild, vec![PathBuf::from("/shop/Shop.Web.csproj")]);
    let of_all = BuildJob::of_solution(BuildTask::Rebuild);

    // Act
    let tasks = [&of_one, &of_all].map(|job| ["/shop/Shop.Web.csproj", "/shop/Shop.Core.csproj"].map(|path| job.task_for(Path::new(path))));

    // Assert
    assert_eq!(tasks, [[BuildTask::Rebuild, BuildTask::Build], [BuildTask::Rebuild, BuildTask::Rebuild]]);
}

/// Covers BUILD-015: a job for no project at all is not one for the whole solution.
#[test]
fn project_paths_when_no_project_was_asked_for_should_not_stand_for_the_solution() {
    // Act
    let none = BuildJob::of_projects(BuildTask::Clean, Vec::new());

    // Assert
    assert_eq!(none.project_paths(), Some([].as_slice()));
    assert_eq!(BuildJob::of_solution(BuildTask::Clean).project_paths(), None);
}
