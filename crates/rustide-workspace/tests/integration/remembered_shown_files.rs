//! Integration tests for [`RememberedShownFiles`] (specs/shell/solution-folder-state.md, SOLSTATE-015; specs/solution-explorer/toolbar.md, SETOOL-026).

use rustide_workspace::{RememberedShownFiles, SolutionFile, fixtures::SolutionOnDisk};
use serde_json::json;

/// Returns the solution of `files` with the projects `App` and `Tools`.
///
/// # Panics
///
/// Panics when it is not valid, which makes the test fail.
#[expect(clippy::expect_used, reason = "a solution that is not valid must fail the test")]
fn solution_of(files: &SolutionOnDisk) -> SolutionFile {
    let text = r#"<Solution><Project Path="App/App.csproj" /><Project Path="Tools/Tools.csproj" /></Solution>"#;
    SolutionFile::parse(&files.solution_path(), text).expect("the solution is valid")
}

/// Covers SETOOL-026: what was written is read again.
#[test]
fn read_when_a_project_was_written_should_return_it() {
    // Arrange
    let files = SolutionOnDisk::new();
    let written = RememberedShownFiles { projects: vec![files.path("Shop/App/App.csproj")] };
    written.write(&files.state_folder(), &files.solution_folder()).expect("the folder is writable");

    // Act
    let read = RememberedShownFiles::read(&files.state_folder(), &solution_of(&files));

    // Assert
    assert_eq!(read, written);
}

/// Covers SOLSTATE-004: without a project the file goes.
#[test]
fn write_when_no_project_is_left_should_forget_the_earlier_ones() {
    // Arrange
    let files = SolutionOnDisk::new();
    let folder = files.state_folder();
    let earlier = RememberedShownFiles { projects: vec![files.path("Shop/App/App.csproj")] };
    earlier.write(&folder, &files.solution_folder()).expect("the folder is writable");

    // Act
    let written = RememberedShownFiles::default().write(&folder, &files.solution_folder());

    // Assert
    assert_eq!((written, RememberedShownFiles::read(&folder, &solution_of(&files))), (Ok(()), RememberedShownFiles::default()));
}

/// Covers SOLSTATE-015: what is no project of the solution is left out.
#[test]
fn read_when_other_things_are_listed_should_leave_them_out() {
    // Arrange
    let files = SolutionOnDisk::new();
    let content = json!({ "kind": "all-files", "format": 1, "projects": [5, "Gone/Gone.csproj", "Tools/Tools.csproj"] });
    files.remember("all-files.json", content.to_string().as_bytes());

    // Act
    let read = RememberedShownFiles::read(&files.state_folder(), &solution_of(&files));

    // Assert
    assert_eq!(read.projects, [files.path("Shop/Tools/Tools.csproj")]);
}
