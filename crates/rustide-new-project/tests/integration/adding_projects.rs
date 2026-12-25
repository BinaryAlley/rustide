//! Integration tests for adding a project that is on the disk already to the open solution, by its path (specs/shell/new-project.md).

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_user_interface::{SolutionService, StatusMessage};
use serde_json::json;

use crate::new_project_shell::{ADD_EXISTING, NewProjectShell, SOLUTION, WITH_LIBRARY, failure, succeeded};

/// Covers NEWPROJ-044, NEWPROJ-050, NEWPROJ-067 and NEWPROJ-068: a path counts from the solution's folder; the solution file is written at once, and what was
/// in it stays; the project is in the open solution; the status bar and the state say so under the number that the command returned.
#[test]
fn add_existing_project_when_a_path_is_given_should_write_the_solution_file_and_show_the_project() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");

    // Act
    let outcome = shell.run(ADD_EXISTING, &[("path", "Library/Library.csproj")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert_eq!(shell.solution_text(), WITH_LIBRARY);
    assert_eq!(shell.projects(), ["App", "Library"]);
    assert_eq!(shell.open_picker_count(), 0);
    let status = shell.status();
    assert!(status.starts_with("Library was added to the solution.") && status.contains("next build"), "{status}");
    assert_eq!((shell.last_addition("number"), shell.last_addition("result")), (json!(1), succeeded()));
    assert_eq!(shell.last_addition("message"), json!(status));
    assert_eq!(shell.last_addition("project"), json!(shell.files.path("Shop/Library/Library.csproj")));
}

/// Covers NEWPROJ-050 and NEWPROJ-065: a project goes into the solution folder that is named, and may lie outside the folder of the solution.
#[test]
fn add_existing_project_when_a_solution_folder_is_named_should_put_the_project_there() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    let shared = shell.files.path("Outside/Shared/Shared.csproj").to_string_lossy().into_owned();

    // Act
    let outcome = shell.run(ADD_EXISTING, &[("path", &shared), ("folder", "Tools")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    let text = shell.solution_text();
    let folder = text.split("<Folder Name=\"/Tools/\">").nth(1).and_then(|rest| rest.split("</Folder>").next()).unwrap_or_default();
    assert!(folder.contains("Path=\"../Outside/Shared/Shared.csproj\""), "{text}");
    assert!(shell.projects().contains(&"Shared".to_owned()));
}

/// Covers NEWPROJ-051, NEWPROJ-064 and NEWPROJ-065: what cannot be added is refused with a reason that names it, and nothing is written.
#[test]
fn add_existing_project_when_it_cannot_be_added_should_say_why_and_write_nothing() {
    let cases = [
        ("App/App.csproj", "", "App is in the solution already"),
        ("Library/../App/App.csproj", "", "App is in the solution already"),
        ("Copy/App.csproj", "", "Another project named App"),
        ("Library/notes.txt", "", "notes.txt is not a project"),
        ("Library/Gone.csproj", "", "Gone.csproj"),
        ("Library/Library.csproj", "Gone", "no solution folder Gone"),
    ];
    for (path, folder, expected) in cases {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");
        shell.files.write("Shop/Copy/App.csproj", "<Project Sdk=\"Microsoft.NET.Sdk\" />");
        shell.files.write("Shop/Library/notes.txt", "");

        // Act
        let outcome = shell.run(ADD_EXISTING, &[("path", path), ("folder", folder)]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "case: {path}, {outcome:?}");
        assert!(shell.status().contains(expected), "case: {path}, {}", shell.status());
        assert_eq!((shell.last_addition("result"), shell.last_addition("message")), (json!("failed"), json!(shell.status())), "case: {path}");
        assert_eq!((shell.solution_text().as_str(), shell.projects().len()), (SOLUTION, 1), "case: {path}");
        assert!(shell.can_add(), "case: {path}, another one can be added");
        assert_eq!(shell.open_picker_count(), 0, "case: {path}, nobody opened a picker");
    }
}

/// Covers FILEOP-095: a solution file that cannot be written stays as it is, the project is not in the open solution, and the status bar says why.
#[test]
fn add_existing_project_when_the_solution_file_is_write_protected_should_say_why() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    let path = shell.files.solution_path();
    let writable = fs::metadata(&path).expect("the solution file is there").permissions();
    let mut protected = writable.clone();
    protected.set_readonly(true);
    fs::set_permissions(&path, protected).expect("the test owns the file");

    // Act
    shell.run(ADD_EXISTING, &[("path", "Library/Library.csproj")]);

    // Assert
    fs::set_permissions(&path, writable).expect("the test owns the file");
    assert_eq!((shell.solution_text().as_str(), shell.projects().len()), (SOLUTION, 1));
    assert!(shell.status().contains("Shop.slnx"), "{}", shell.status());
    assert_eq!(shell.last_addition("result"), json!("failed"));
}

/// Covers NEWPROJ-050 and the edge case of a solution that another program changed: the project is added to what is in the file, not to what was read before.
#[test]
fn add_existing_project_when_another_program_changed_the_solution_should_keep_that_change() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    shell.files.write("Shop/Shop.slnx", SOLUTION.replace("kept", "changed meanwhile"));

    // Act
    shell.run(ADD_EXISTING, &[("path", "Library/Library.csproj")]);

    // Assert
    assert_eq!(shell.solution_text(), WITH_LIBRARY.replace("kept", "changed meanwhile"));
}

/// Covers NEWPROJ-066: when the solution is closed before the project was written, nothing is written, and the state says that it was cancelled.
#[test]
fn add_existing_project_when_the_solution_is_closed_meanwhile_should_write_nothing() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");

    // Act
    let outcome = shell.start(ADD_EXISTING, &[("path", "Library/Library.csproj")]);
    shell.context.update(|app| shell.solution.update(app, SolutionService::close));
    shell.context.run_until_parked();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(shell.solution_text(), SOLUTION);
    assert_eq!(shell.last_addition("result"), json!("cancelled"));
    assert_eq!(shell.status(), StatusMessage::READY, "what the closed solution was about is not told any more");
}

/// Covers NEWPROJ-068: a `folder` or `path` with nothing in it names nothing.
#[test]
fn add_existing_project_when_the_path_is_empty_should_fail() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");

    // Act
    let outcome = shell.run(ADD_EXISTING, &[("path", "  ")]);

    // Assert
    assert!(!failure(&outcome).is_empty(), "{outcome:?}");
    assert_eq!(shell.solution_text(), SOLUTION);
}
