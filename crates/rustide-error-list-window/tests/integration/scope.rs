//! Integration tests for the scope of the Error List (ERRORLIST-019): which entries it shows, its box, and the title of the window.

use rustide_commands::CommandOutcome;
use rustide_user_interface::ProjectUsedLast;
use rustide_workspace::{EntryPlace, EntryProject, ErrorListEntry, Severity, SourcePosition, fixtures::SampleSolutionLoad};
use serde_json::json;

use crate::error_list_shell::{ENTRIES_STATE, ErrorListShell, click, control_selector, homeless, text_in};

/// The command of the box.
const SET_SCOPE: &str = "error-list.set-scope";

/// Returns an error that says `description`, in the file `file` of the project `project` of the sample solution.
fn in_project(project: &str, file: &str, description: &str) -> ErrorListEntry {
    let sample = SampleSolutionLoad::new();
    ErrorListEntry {
        project: Some(EntryProject { path: sample.project_path(project), name: project.to_owned() }),
        place: Some(EntryPlace { path: sample.project_file(project, file), start: Some(SourcePosition { line: 1, column: Some(1) }), end: None }),
        ..homeless(Severity::Error, description)
    }
}

/// Returns the shell with an entry in two files of `Sample.App`, one in `Sample.Library` and one in no file, and no document open.
fn shell() -> Result<ErrorListShell, String> {
    ErrorListShell::with_entries([
        homeless(Severity::Error, "homeless"),
        in_project("Sample.App", "Program.cs", "program"),
        in_project("Sample.App", "Models/Customer.cs", "customer"),
        in_project("Sample.Library", "Services/OrderService.cs", "service"),
    ])
}

/// Opens the file `file` of the project `project` in `shell`.
fn open(shell: &ErrorListShell, project: &str, file: &str) {
    shell.open_document(&SampleSolutionLoad::new().project_file(project, file).display().to_string());
}

/// Returns the descriptions shown in `shell`, in alphabetical order.
fn shown(shell: &ErrorListShell) -> Vec<String> {
    let mut descriptions = shell.descriptions();
    descriptions.sort_unstable();
    descriptions
}

/// Covers ERRORLIST-019: the entries of each scope, and what the box, the title and the state say of it.
#[test]
fn set_scope_when_run_with_each_scope_should_show_its_entries_and_name_it() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    open(&shell, "Sample.Library", "Services/OrderService.cs");
    open(&shell, "Sample.App", "Program.cs");
    let cases: [(&str, &str, &str, &[&str]); 5] = [
        ("current-project", "Current Project", "Error List - Current Project (Sample.App)", &["customer", "program"]),
        ("current-document", "Current Document", "Error List - Current Document (Program.cs)", &["program"]),
        ("changed-documents", "Changed Documents", "Error List - Changed Documents", &[]),
        ("open-documents", "Open Documents", "Error List - Open Documents", &["program", "service"]),
        ("entire-solution", "Entire Solution", "Error List", &["customer", "homeless", "program", "service"]),
    ];

    for (scope, label, title, expected) in cases {
        // Act
        let outcome = shell.run(SET_SCOPE, &[("scope", scope)]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "scope: {scope}");
        assert_eq!(shown(&shell), expected, "scope: {scope}");
        assert_eq!((text_in(&shell.control(SET_SCOPE), "text"), shell.window_state("title")), (label.to_owned(), json!(title)), "scope: {scope}");
        assert_eq!(shell.state(ENTRIES_STATE).get("scope"), Some(&json!(scope)));
    }
}

/// Covers ERRORLIST-011 and ERRORLIST-019: a severity's button says how many of its entries the scope leaves.
#[test]
fn set_scope_when_it_hides_entries_should_count_those_that_are_left() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    open(&shell, "Sample.App", "Program.cs");

    // Act
    shell.run(SET_SCOPE, &[("scope", "current-project")]);

    // Assert
    assert_eq!(text_in(&shell.control("error-list.toggle-errors"), "text"), "2 of 4 Errors");
    assert_eq!(shell.state(ENTRIES_STATE).pointer("/counts/errors"), Some(&json!({ "shown": 2, "total": 4 })));
}

/// Covers ERRORLIST-019: the list follows when another document becomes the active one, and takes in entries that arrive.
#[test]
fn list_when_another_document_is_active_or_entries_arrive_should_follow_the_scope() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    open(&shell, "Sample.App", "Program.cs");
    shell.run(SET_SCOPE, &[("scope", "current-project")]);
    let before = shown(&shell);

    // Act
    open(&shell, "Sample.Library", "Services/OrderService.cs");
    let of_library = (shown(&shell), shell.window_state("title"));
    shell.publish([in_project("Sample.Library", "Helpers/MyCustomerHelper.cs", "helper"), in_project("Sample.App", "Program.cs", "later")]);

    // Assert
    assert_eq!(before, ["customer", "program"]);
    assert_eq!(of_library, (vec!["service".to_owned()], json!("Error List - Current Project (Sample.Library)")));
    assert_eq!(shown(&shell), ["helper", "service"]);
}

/// Covers ERRORLIST-019: the current project is that of the item selected in Solution Explorer, or that of the active document, whichever was used last.
#[test]
fn current_project_when_an_item_is_selected_after_the_document_should_be_that_of_the_item() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    open(&shell, "Sample.App", "Program.cs");
    shell.run(SET_SCOPE, &[("scope", "current-project")]);

    // Act
    let library = SampleSolutionLoad::new().project_path("Sample.Library");
    shell.context.update(|app| ProjectUsedLast::select(app, Some(library)));
    shell.context.run_until_parked();
    let after_item = (shown(&shell), shell.window_state("title"));
    open(&shell, "Sample.App", "Models/Customer.cs");

    // Assert
    assert_eq!(after_item, (vec!["service".to_owned()], json!("Error List - Current Project (Sample.Library)")));
    assert_eq!(shown(&shell), ["customer", "program"], "the document was used last");
}

/// Covers ERRORLIST-005 and ERRORLIST-019: a scope without entries says that the filters hide them, and no document means no entry.
#[test]
fn set_scope_when_no_document_is_open_should_show_no_entry_and_say_why() {
    // Arrange
    let shell = shell().expect("the shell can be set up");

    // Act
    shell.run(SET_SCOPE, &[("scope", "current-document")]);

    // Assert
    assert_eq!(shown(&shell), Vec::<String>::new());
    assert_eq!(shell.window_state("message"), json!("No entry matches the filters."));
    assert_eq!(shell.window_state("title"), json!("Error List - Current Document"));
}

/// Covers ERRORLIST-061: a scope that there is not is refused with a message that names it, and nothing changes.
#[test]
fn set_scope_when_there_is_no_such_scope_should_refuse_it() {
    // Arrange
    let shell = shell().expect("the shell can be set up");

    // Act
    let outcome = shell.run(SET_SCOPE, &[("scope", "Entire Solution")]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("\"Entire Solution\"")), "outcome: {outcome:?}");
    assert_eq!(shown(&shell).len(), 4);
}

/// Covers ERRORLIST-019: a click on the box opens the list of the scopes, in which Down and Enter choose one.
#[test]
fn click_when_on_the_box_of_the_scope_should_open_the_list_of_the_scopes() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    open(&shell, "Sample.App", "Program.cs");
    let mut window = shell.open_window();

    // Act
    click(&mut window, control_selector(SET_SCOPE));
    let is_open = shell.window_state("isScopeListOpen");
    window.simulate_keystrokes("down down enter");
    window.run_until_parked();

    // Assert
    assert_eq!((is_open, shell.window_state("isScopeListOpen")), (json!(true), json!(false)));
    assert_ne!(text_in(&shell.control(SET_SCOPE), "text"), "Entire Solution");
}
