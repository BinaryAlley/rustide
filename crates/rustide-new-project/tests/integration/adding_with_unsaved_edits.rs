//! Integration tests for adding a project while the solution file has unsaved edits (FILEOP-094, FILEOP-162, NEWPROJ-044).

use std::fs;

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_user_interface::SolutionService;
use serde_json::json;

use crate::new_project_shell::{ADD_EXISTING, NewProjectShell, SOLUTION, WITH_LIBRARY, succeeded};

/// The kind of the question.
const KIND: &str = "new-project.save-solution-file";

/// Covers FILEOP-094 and FILEOP-162 for what is unsaved in the Configuration Manager: the question comes before anything happens; Cancel changes nothing, and
/// Save and Continue saves first and adds the project to what was saved.
#[test]
fn add_existing_project_when_the_configurations_are_unsaved_should_ask_first() {
    for answer in ["cancel", "save"] {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");
        let saved = "<Solution>\n  <!-- saved -->\n  <Folder Name=\"/Tools/\" />\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
        let save_count = shell.change_solution_file(Ok(saved));

        // Act
        shell.run(ADD_EXISTING, &[("path", "Library/Library.csproj")]);
        let question = shell.state("shell.question");
        let (text_while_asked, can_add_while_asked) = (shell.solution_text(), shell.can_add());
        shell.answer(CommandOrigin::User, answer);

        // Assert
        assert_eq!(question["kind"], json!(KIND), "case: {answer}, {question}");
        assert_eq!(question["question"], json!("Shop.slnx has unsaved edits, and this operation changes the file."), "case: {answer}");
        assert_eq!((text_while_asked.as_str(), can_add_while_asked), (SOLUTION, false), "case: {answer}");
        if answer == "save" {
            assert_eq!(shell.solution_text(), WITH_LIBRARY.replace("kept", "saved"));
            assert_eq!((*save_count.borrow(), shell.last_addition("result")), (1, succeeded()));
        } else {
            assert_eq!((shell.solution_text().as_str(), *save_count.borrow()), (SOLUTION, 0));
            assert_eq!((shell.last_addition("result"), shell.projects().len()), (json!("cancelled"), 1));
        }
        assert!(shell.can_add(), "case: {answer}, another one can be added");
    }
}

/// Covers FILEOP-094 for the solution file in an editor: what was typed is saved, and the project comes beside it.
#[test]
fn add_existing_project_when_the_solution_file_is_open_with_edits_should_keep_them() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    let path = shell.files.solution_path().to_string_lossy().into_owned();
    shell.run("file.open-file", &[("path", &path)]);
    let place = SOLUTION.find("kept").unwrap_or_default().to_string();
    let selected = shell.run("editor.set-selection", &[("path", &path), ("anchor", &place), ("head", &place)]);
    let typed = shell.run("editor.insert-text", &[("path", &path), ("text", "typed and ")]);
    assert_eq!((selected, typed), (CommandOutcome::Completed, CommandOutcome::Completed));

    // Act
    shell.run(ADD_EXISTING, &[("path", "Library/Library.csproj")]);
    let kind = shell.question().map(|(_, kind)| kind);
    let text_while_asked = shell.solution_text();
    shell.answer(CommandOrigin::User, "save");

    // Assert
    assert_eq!((kind.as_deref(), text_while_asked.as_str()), (Some(KIND), SOLUTION));
    assert_eq!(shell.solution_text(), WITH_LIBRARY.replace("kept", "typed and kept"), "{}", shell.status());
}

/// Covers NEWPROJ-064: nobody is asked about a project that is refused anyway.
#[test]
fn add_existing_project_when_it_is_refused_should_not_ask() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    let save_count = shell.change_solution_file(Ok(SOLUTION));

    // Act
    shell.run(ADD_EXISTING, &[("path", "App/App.csproj")]);

    // Assert
    assert_eq!((shell.question(), *save_count.borrow()), (None, 0));
    assert_eq!(shell.last_addition("result"), json!("failed"));
}

/// Covers FILEOP-094: when what is unsaved cannot be saved, the project is not added, and the status bar says why.
#[test]
fn add_existing_project_when_saving_fails_should_add_nothing() {
    // Arrange
    let shell = NewProjectShell::new().expect("the shell can be set up");
    let _save_count = shell.change_solution_file(Err("the disk is full"));

    // Act
    shell.run(ADD_EXISTING, &[("path", "Library/Library.csproj")]);
    shell.answer(CommandOrigin::User, "save");

    // Assert
    assert_eq!((shell.solution_text().as_str(), shell.status().as_str()), (SOLUTION, "the disk is full"));
    assert_eq!(shell.last_addition("result"), json!("failed"));
}

/// Covers NEWPROJ-066 and FILEOP-094: what another program wrote while the question was open stays, and a solution that was closed meanwhile gets nothing.
#[test]
fn add_existing_project_when_things_change_while_the_question_is_open_should_go_by_what_is_there_then() {
    for is_closed in [false, true] {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");
        let changed = "<Solution>\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
        shell.change_solution_file(Ok(changed));
        shell.run(ADD_EXISTING, &[("path", "Library/Library.csproj")]);

        // Act
        if is_closed {
            shell.context.update(|app| shell.solution.update(app, SolutionService::close));
            shell.context.run_until_parked();
            fs::write(shell.files.solution_path(), changed).expect("the folder is writable");
        }
        shell.answer(CommandOrigin::User, "save");

        // Assert
        assert_eq!(shell.solution_text().contains("Library"), !is_closed, "closed: {is_closed}");
        assert_eq!(shell.last_addition("result"), json!(if is_closed { "cancelled" } else { "succeeded" }), "closed: {is_closed}");
    }
}

/// Covers NEWPROJ-072 and QUESTION-065: the question says whether an agent has begun the addition, so that a person knows whose project they let in.
#[test]
fn add_existing_project_when_an_agent_has_begun_should_say_so_in_the_question() {
    for is_an_agents in [true, false] {
        // Arrange
        let shell = NewProjectShell::new().expect("the shell can be set up");
        shell.change_solution_file(Ok(SOLUTION));

        // Act
        shell.start_adding(is_an_agents, "Library/Library.csproj");
        shell.context.run_until_parked();

        // Assert
        let question = shell.state("shell.question");
        assert_eq!((&question["kind"], &question["causedBy"]), (&json!(KIND), &json!(if is_an_agents { "agent" } else { "user" })), "{question}");
    }
}
