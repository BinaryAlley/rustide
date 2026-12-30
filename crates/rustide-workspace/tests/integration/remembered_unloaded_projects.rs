//! Integration tests for [`RememberedUnloadedProjects`] (specs/shell/solution-folder-state.md, SOLSTATE-014).

use std::env;

use rustide_workspace::{RememberedUnloadedProjects, fixtures::SolutionOnDisk};
use serde_json::json;

/// Covers SOLSTATE-014 and SECTX-055: projects inside the solution's folder and outside of it are read again as they were.
#[test]
fn read_when_projects_were_written_should_return_them() {
    // Arrange
    let files = SolutionOnDisk::new();
    let outside = env::temp_dir().join("Elsewhere").join("Tools.csproj");
    let written = RememberedUnloadedProjects { projects: vec![files.path("Core/Core.csproj"), outside] };

    // Act
    written.write(&files.state_folder()).expect("the folder is writable");
    let read = RememberedUnloadedProjects::read(&files.state_folder());

    // Assert
    assert_eq!(read, Some(written));
}

/// Covers SOLSTATE-004 and SOLSTATE-014: once every project is loaded the file goes.
#[test]
fn write_when_no_project_is_unloaded_should_forget_the_earlier_ones() {
    // Arrange
    let files = SolutionOnDisk::new();
    let folder = files.state_folder();
    RememberedUnloadedProjects { projects: vec![files.path("Core/Core.csproj")] }.write(&folder).expect("the folder is writable");

    // Act
    let written = RememberedUnloadedProjects::default().write(&folder);

    // Assert
    assert_eq!((written, RememberedUnloadedProjects::read(&folder)), (Ok(()), None));
}

/// Covers SOLSTATE-014: what is no path, or leads out of the solution's folder on a detour, is left out.
#[test]
fn read_when_a_path_makes_no_sense_should_leave_it_out() {
    // Arrange
    let files = SolutionOnDisk::new();
    let folder = files.state_folder();
    let content = json!({ "kind": "unloaded-projects", "format": 1, "projects": [5, null, "", "../Up.csproj", "a\u{0}b", "Core/Core.csproj"] });
    folder.write(&SolutionOnDisk::state_name("unloaded-projects.json"), content.to_string().as_bytes()).expect("the folder is writable");

    // Act
    let read = RememberedUnloadedProjects::read(&folder);

    // Assert
    // The paths start in the folder of the solution.
    assert_eq!(read, Some(RememberedUnloadedProjects { projects: vec![files.path("Shop/Core/Core.csproj")] }));
}
