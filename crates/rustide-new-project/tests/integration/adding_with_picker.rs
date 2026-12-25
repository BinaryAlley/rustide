//! Integration tests for choosing the project that is added in the picker, which only a person can do (NEWPROJ-050, NEWPROJ-051, NEWPROJ-063).

use rustide_commands::CommandOutcome;
use rustide_user_interface::SolutionService;

use crate::new_project_shell::{ADD_EXISTING, NewProjectShell, SOLUTION, WITH_LIBRARY, succeeded};

/// Covers NEWPROJ-050: without a path the picker opens, and the project that is chosen there is added.
#[test]
fn add_existing_project_when_a_person_chooses_a_project_should_add_it() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");

    // Act
    let outcome = shell.run(ADD_EXISTING, &[]);
    let opened_count = shell.open_picker_count();
    let taken = shell.choose("Shop/Library/Library.csproj");

    // Assert
    assert_eq!((outcome, opened_count, taken), (CommandOutcome::Completed, 1, Ok(())));
    assert_eq!((shell.solution_text().as_str(), shell.last_addition("result")), (WITH_LIBRARY, succeeded()));
    assert_eq!(shell.open_picker_count(), 0);
}

/// Covers NEWPROJ-051 and NEWPROJ-064: after a refusal the picker opens again, for the same solution folder, until something can be added or nothing is chosen.
#[test]
fn add_existing_project_when_the_choice_is_refused_should_open_the_picker_again() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    shell.files.write("Shop/notes.txt", "");
    shell.run(ADD_EXISTING, &[("folder", "Tools")]);

    for (refused, expected) in [("Shop/App/App.csproj", "App is in the solution already"), ("Shop/notes.txt", "notes.txt is not a project")] {
        // Act
        let taken = shell.choose(refused);

        // Assert
        assert_eq!((taken, shell.open_picker_count()), (Ok(()), 1), "case: {refused}");
        assert!(shell.status().contains(expected), "case: {refused}, {}", shell.status());
        assert_eq!(shell.solution_text(), SOLUTION, "case: {refused}");
    }
    let taken = shell.choose("Shop/Library/Library.csproj");
    let text = shell.solution_text();
    let folder = text.split("<Folder Name=\"/Tools/\">").nth(1).and_then(|rest| rest.split("</Folder>").next()).unwrap_or_default();
    assert_eq!((taken, shell.open_picker_count()), (Ok(()), 0));
    assert!(folder.contains("Path=\"Library/Library.csproj\""), "{text}");
}

/// Covers NEWPROJ-065: no other project can help when the solution folder is gone, so the picker does not open again.
#[test]
fn add_existing_project_when_the_solution_folder_is_gone_should_leave_the_picker_closed() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    shell.run(ADD_EXISTING, &[("folder", "Gone")]);

    // Act
    let taken = shell.choose("Shop/Library/Library.csproj");

    // Assert
    assert_eq!((taken, shell.open_picker_count()), (Ok(()), 0));
    assert!(shell.status().contains("no solution folder Gone"), "{}", shell.status());
}

/// Covers NEWPROJ-066: what was chosen for a solution that is not open any more is not added to the one that is open now.
#[test]
fn add_existing_project_when_another_solution_is_open_after_the_choice_should_add_nothing() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    shell.run(ADD_EXISTING, &[]);
    let load = shell.files.load();
    let text = shell.solution_text();
    shell.context.update(|app| {
        shell.solution.update(app, SolutionService::close);
        shell.solution.update(app, |service, context| service.open_load(load, context));
    });
    shell.context.run_until_parked();

    // Act
    let taken = shell.choose("Shop/Library/Library.csproj");

    // Assert
    assert!(taken.is_err_and(|reason| reason.contains("closed")));
    assert_eq!((shell.solution_text(), shell.open_picker_count()), (text, 0));
}
