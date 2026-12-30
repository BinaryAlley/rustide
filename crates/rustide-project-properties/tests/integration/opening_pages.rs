//! Behavior tests for opening the pages, searching them and following the solution, driven by commands as automation does it.

use std::fs;

use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, SelectedProject, SolutionService};
use rustide_workspace::NodeKey;
use serde_json::{Value, json};

use crate::properties_shell::{GATE, PropertiesShell};

/// Covers PROJPROP-001: each project has a page of its own, and opening it again puts its tab in front.
#[test]
fn open_when_a_page_is_open_should_put_it_in_front() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    shell.run("project-properties.open", &[("project", "River.Core")]);

    // Act
    let again = shell.run("project-properties.open", &[("project", "river.gate")]);

    // Assert
    assert_eq!((again, shell.titles()), (CommandOutcome::Completed, vec!["River.Core".to_owned(), "River.Gate".to_owned()]));
    assert_eq!(shell.page("/title"), "River.Gate");
}

/// Covers SECTX-057 and SECTX-058: the page of a project that is unloaded closes, that of another one stays, and it cannot be opened until it is loaded.
#[test]
fn open_when_the_project_is_unloaded_should_close_its_page_and_say_why_there_is_none() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    shell.run("project-properties.open", &[("project", "River.Core")]);
    let gate = shell.project("River.Gate");
    shell.context.update(|app| shell.solution.update(app, |service, context| service.unload_projects(&[gate], context)));
    shell.context.run_until_parked();

    // Act
    let outcome = shell.run("project-properties.open", &[("project", "River.Gate")]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("is unloaded")), "{outcome:?}");
    assert_eq!(shell.titles(), ["River.Core"]);
}

/// Covers PROJPROP-051 and SETREE-047: a container project has no page, neither by its name nor when it is selected, and both rows are dimmed for it.
#[test]
fn open_when_the_project_is_a_container_project_should_say_that_it_has_no_page() {
    // Arrange
    let (shell, container) = PropertiesShell::with_container_project(GATE).expect("the shell starts");
    let commands = ["project-properties.open", "solution-explorer.properties"].map(CommandId::new);
    let is_enabled = |asked: &PropertiesShell| commands.map(|command| asked.context.read(|app| CommandDispatcher::is_enabled(app, command)));
    let other = shell.project("River.Core");
    shell.context.update(|app| SelectedProject::select(app, Some(other)));
    let before = is_enabled(&shell);
    shell.context.update(|app| SelectedProject::select(app, Some(container.clone())));
    let node = NodeKey::of_project(&container).to_string();

    // Act
    let outcomes = [shell.run("project-properties.open", &[("project", "River.Stack")]), shell.run("solution-explorer.properties", &[("node", &node)])];

    // Assert
    for outcome in outcomes {
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("River.Stack is a container project")), "{outcome:?}");
    }
    assert_eq!((before, is_enabled(&shell)), ([true, true], [false, false]));
    assert_eq!(shell.titles().len(), 0);
}

/// Covers PROJPROP-001: Alt+Enter in the Solution Explorer opens the page of the selected project, and nothing for another row.
#[test]
fn open_selected_when_a_project_is_selected_should_open_its_page() {
    // Arrange
    let shell = PropertiesShell::new(GATE).expect("the shell starts");
    let elsewhere = shell.files.path("Outside/Other.csproj");
    shell.context.update(|app| SelectedProject::select(app, Some(elsewhere)));
    let without = shell.run("solution-explorer.properties", &[]);
    let project = shell.project("River.Core");
    shell.context.update(|app| SelectedProject::select(app, Some(project)));

    // Act
    let selected = shell.run("solution-explorer.properties", &[]);

    // Assert
    assert!(matches!(without, CommandOutcome::Failed { .. }), "{without:?}");
    assert_eq!((selected, shell.titles()), (CommandOutcome::Completed, vec!["River.Core".to_owned()]));
}

/// Covers PROJPROP-001: the row at the end of the Project menu names the project.
#[test]
fn open_when_a_page_is_in_front_should_be_labelled_with_its_project() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");

    // Act
    let label = shell.context.read(|app| CommandDispatcher::label(app, CommandId::new("project-properties.open")));

    // Assert
    assert_eq!(label.as_ref(), "River.Gate Properties");
}

/// Covers PROJPROP-010, PROJPROP-011 and PROJPROP-012.
#[test]
fn search_when_a_text_is_typed_should_keep_the_rows_that_have_it() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    let all = shell.properties();

    // Act
    shell.run("project-properties.search", &[("text", "DOCUMENTATION")]);
    let found = shell.properties();
    shell.change("project-properties.set", &[("property", "documentation-file"), ("value", "true")]);
    let with_new_row = shell.properties();
    shell.run("project-properties.search", &[("text", "no such words")]);
    let nothing = (shell.properties(), shell.page("/message"));
    shell.run("project-properties.search", &[]);

    // Assert
    assert_eq!(found, ["documentation-file"]);
    assert_eq!(with_new_row, ["documentation-file", "documentation-file-path"]);
    assert!(nothing.0.is_empty() && nothing.1.as_str().is_some_and(|text| text.contains("no such words")), "{nothing:?}");
    assert_eq!((shell.properties().len(), shell.page("/message")), (all.len() + 1, Value::Null));
    assert_eq!(shell.page("/section"), json!({ "category": "Application", "section": "General" }), "the page is at its beginning");
}

/// Covers PROJPROP-004.
#[test]
fn show_section_when_a_category_is_named_should_go_to_its_first_section() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");

    // Act
    let shown = shell.run("project-properties.show-section", &[("category", "build")]);
    let unknown = shell.run("project-properties.show-section", &[("category", "Build"), ("section", "Nothing")]);

    // Assert
    assert_eq!((shown, shell.page("/section")), (CommandOutcome::Completed, json!({ "category": "Build", "section": "General" })));
    assert!(matches!(unknown, CommandOutcome::Failed { .. }), "{unknown:?}");
}

/// Covers PROJPROP-035: a change by another program shows without a question, and what is broken is said until it is repaired.
#[test]
fn follow_changes_when_the_file_changes_outside_should_show_it() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    let project = shell.project("River.Gate");

    // Act
    fs::write(&project, GATE.replace("enable", "disable")).expect("the file can be written");
    shell.wait_until(|waiting| waiting.property("nullable", "/values/0/written") == "disable");
    fs::write(&project, "<Project").expect("the file can be written");
    shell.wait_until(|waiting| waiting.page("/isBroken") == true);
    let refused = shell.run("project-properties.set", &[("property", "nullable"), ("value", "enable")]);
    fs::write(&project, GATE).expect("the file can be written");
    shell.wait_until(|waiting| waiting.page("/isBroken") == false);

    // Assert
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{refused:?}");
    assert_eq!(shell.property("nullable", "/values/0/written"), "enable");
}

/// Covers the edge case of a project that is gone: its page closes.
#[test]
fn follow_solution_when_the_solution_closes_should_close_the_pages() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");

    // Act
    shell.context.update(|app| shell.solution.update(app, SolutionService::close));
    shell.context.run_until_parked();

    // Assert
    assert_eq!((shell.titles(), shell.page("")), (Vec::new(), Value::Null));
}
