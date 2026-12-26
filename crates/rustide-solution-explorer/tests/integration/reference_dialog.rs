//! Integration tests for the dialog for references to projects (specs/solution-explorer/references.md, REFS-001 to REFS-014 and REFS-050 to REFS-052).

use std::{fs, time::Duration};

use gpui::{Modifiers, VisualTestContext};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, DELETE_FILES, StateRegistry};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    reference_shell::{
        ADD_PROJECT_REFERENCE, CANCEL_REFERENCES, CONFIRM_REFERENCES, ReferenceShell, SEARCH_REFERENCES, SELECT_REFERENCE, TOGGLE_REFERENCE, failed_message,
        outline, project_text, write_project,
    },
    search_shell::{bounds_of, click, point_at},
};

/// Returns the value `name` of the dialog's state.
fn value(shell: &ReferenceShell, name: &str) -> Value {
    shell.dialog().get(name).cloned().unwrap_or_default()
}

/// Opens the main window, and the dialog for `project` over it, or returns `None` when that has no window.
fn open_window(shell: &mut ReferenceShell, project: &str) -> Option<(VisualTestContext, VisualTestContext)> {
    let main = shell.files.shell.open_window();
    shell.open(project);
    let dialog = dialog_beside(shell, &main)?;
    Some((main, dialog))
}

/// Returns the window of the dialog, which is not `main`.
fn dialog_beside(shell: &ReferenceShell, main: &VisualTestContext) -> Option<VisualTestContext> {
    shell.files.shell.context.run_until_parked();
    let mut first = main.clone();
    let main_window = first.update(|window, _| window.window_handle());
    let window = shell.files.shell.context.windows().into_iter().find(|window| *window != main_window)?;
    Some(VisualTestContext::from_window(window, &shell.files.shell.context))
}

/// Covers REFS-001, REFS-003 and REFS-051: every other project by name with its path, those that are referenced checked, and nothing selected.
#[test]
fn dialog_when_it_opens_should_list_the_other_projects_and_check_the_referenced_ones() {
    // Arrange
    let shell = ReferenceShell::new(1, &[("Sample.Library", &["Sample.Standard"])]).expect("the shell can be set up");

    // Act
    let outcome = shell.open("Sample.Library");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((value(&shell, "project"), value(&shell, "projectPath")), (json!("Sample.Library"), json!(shell.path("Sample.Library"))));
    assert_eq!(shell.rows(), ["- Further0000", "- Sample.Listing", "x Sample.Standard"]);
    assert_eq!(shell.row_value("Sample.Standard", "path"), json!(shell.path("Sample.Standard")));
    assert_eq!((value(&shell, "searchText"), value(&shell, "selectedReference")), (json!(""), Value::Null));
    assert_eq!((value(&shell, "message"), value(&shell, "isConfirmEnabled")), (Value::Null, json!(true)));
}

/// Covers the edge case of a solution with one project.
#[test]
fn dialog_when_there_is_no_other_project_should_say_so() {
    // Arrange
    let shell = ReferenceShell::with_solution(r#"<Project Path="Sample.Library/Sample.Library.csproj" />"#).expect("the shell can be set up");

    // Act
    shell.open("Sample.Library");

    // Assert
    assert_eq!((shell.rows().len(), value(&shell, "rowsMessage")), (0, json!("The solution has no other project.")));
}

/// Covers REFS-051: one dialog at a time, and its commands need it.
#[test]
fn dialog_commands_when_it_is_open_or_closed_should_say_what_is_wrong() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let path = shell.path("Sample.Standard");
    let commands: [(&str, &[(&str, &str)]); 5] = [
        (SELECT_REFERENCE, &[("project", &path)]),
        (TOGGLE_REFERENCE, &[("project", &path)]),
        (SEARCH_REFERENCES, &[("text", "a")]),
        (CONFIRM_REFERENCES, &[]),
        (CANCEL_REFERENCES, &[]),
    ];

    // Act
    let while_closed: Vec<CommandOutcome> = commands.iter().map(|(id, pairs)| shell.run(id, pairs)).collect();
    shell.open("Sample.Library");
    let second = shell.open("Sample.Library");
    let without_selection = shell.run(TOGGLE_REFERENCE, &[]);
    let unknown = shell.run(SELECT_REFERENCE, &[("project", "Sample.Nothing.csproj")]);

    // Assert
    for outcome in while_closed {
        assert_eq!(failed_message(&outcome), "The dialog for references is not open.");
    }
    assert_eq!(failed_message(&second), "The dialog for references is open already.");
    assert_eq!(failed_message(&without_selection), "No project is selected.");
    assert_eq!(failed_message(&unknown), "The dialog does not list Sample.Nothing.csproj.");
}

/// Covers REFS-054 for the dialog: another spelling of a path leads to the row of the same project.
#[test]
fn toggle_reference_when_a_path_is_spelled_differently_should_find_the_row() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    shell.open("Sample.Library");
    let spelled = shell.files.files.path("Sample.Library").join("..").join("Sample.Standard").join("Sample.Standard.csproj");

    // Act
    let outcome = shell.run_as_an_agent(TOGGLE_REFERENCE, &[("project", &spelled.to_string_lossy())]);

    // Assert
    assert_eq!((outcome, shell.rows()), (CommandOutcome::Completed, vec!["- Sample.Listing".to_owned(), "x Sample.Standard".to_owned()]));
}

/// Covers REFS-004, REFS-006 and REFS-013: several checks are carried out by one OK, in one operation, and the dialog closes.
#[test]
fn confirm_references_when_checks_changed_should_add_and_remove_in_one_step() {
    // Arrange
    let shell = ReferenceShell::new(2, &[("Sample.Library", &["Sample.Standard"])]).expect("the shell can be set up");
    shell.open("Sample.Library");
    for project in ["Further0000", "Further0001", "Sample.Standard"] {
        shell.toggle(project);
    }
    let checked = shell.rows();

    // Act
    let outcome = shell.run(CONFIRM_REFERENCES, &[]);

    // Assert
    assert_eq!(checked, ["x Further0000", "x Further0001", "- Sample.Listing", "- Sample.Standard"]);
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!((shell.files.results(), shell.dialog()), (vec!["succeeded".to_owned()], Value::Null));
    assert_eq!(shell.referenced("Sample.Library"), ["Further0000", "Further0001"]);
    assert_eq!(shell.text("Sample.Library"), project_text(&["Further0000", "Further0001"]));
}

/// Covers REFS-006: OK without a change closes the dialog and writes nothing, also after a check was turned over twice.
#[test]
fn confirm_references_when_nothing_changed_should_only_close() {
    // Arrange
    let shell = ReferenceShell::new(0, &[("Sample.Library", &["Sample.Standard"])]).expect("the shell can be set up");
    let before = shell.text("Sample.Library");
    shell.open("Sample.Library");
    shell.toggle("Sample.Standard");
    shell.toggle("Sample.Standard");

    // Act
    let outcome = shell.run(CONFIRM_REFERENCES, &[]);

    // Assert
    assert_eq!((outcome, shell.dialog()), (CommandOutcome::Completed, Value::Null));
    assert_eq!((shell.text("Sample.Library"), shell.files.operations().len()), (before, 0));
}

/// Covers REFS-006: Cancel changes nothing.
#[test]
fn cancel_references_when_checks_changed_should_change_nothing() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let before = shell.text("Sample.Library");
    shell.open("Sample.Library");
    shell.toggle("Sample.Standard");

    // Act
    shell.run(CANCEL_REFERENCES, &[]);

    // Assert
    assert_eq!((shell.dialog(), shell.text("Sample.Library")), (Value::Null, before));
}

/// Covers REFS-005: what is in the name counts in any letter case, checks stay, and a sentence with the words stands there when nothing is found.
#[test]
fn search_references_when_a_text_is_given_should_keep_the_rows_with_it_and_the_checks() {
    // Arrange
    let shell = ReferenceShell::new(1, &[]).expect("the shell can be set up");
    shell.open("Sample.Library");
    shell.toggle("Further0000");

    // Act
    shell.run(SEARCH_REFERENCES, &[("text", "STAN")]);
    let found = shell.rows();
    shell.toggle("Sample.Standard");
    shell.run(SEARCH_REFERENCES, &[("text", "maps")]);
    let nothing = (shell.rows(), value(&shell, "rowsMessage"));
    shell.run(SEARCH_REFERENCES, &[("text", "")]);

    // Assert
    assert_eq!(found, ["- Sample.Standard"]);
    assert_eq!(nothing, (Vec::new(), json!("No project has \"maps\" in its name.")));
    assert_eq!(shell.rows(), ["x Further0000", "- Sample.Listing", "x Sample.Standard"]);
}

/// Covers REFS-009: the row of a project that depends on this one is disabled, directly or through others, and says through which projects.
#[test]
fn dialog_when_a_project_depends_on_this_one_should_disable_its_row_and_say_why() {
    // Arrange
    let references: [(&str, &[&str]); 2] = [("Sample.Library", &["Sample.Standard"]), ("Sample.Standard", &["Further0000"])];
    let shell = ReferenceShell::new(2, &references).expect("the shell can be set up");

    // Act
    shell.open("Further0000");
    let refused = shell.toggle("Sample.Library");

    // Assert
    assert_eq!(shell.rows(), ["- Further0001", "-! Sample.Library", "- Sample.Listing", "-! Sample.Standard"]);
    let through = "Sample.Library cannot be added, because it depends on Further0000 through Sample.Standard.";
    assert_eq!(shell.row_value("Sample.Library", "reason"), json!(through));
    assert_eq!(shell.row_value("Sample.Standard", "reason"), json!("Sample.Standard cannot be added, because it references Further0000 itself."));
    assert_eq!(failed_message(&refused), through);
}

/// Covers REFS-009: the circle is found through all projects of a long chain.
#[test]
fn dialog_when_projects_form_a_long_chain_should_find_the_circle_through_all_of_them() {
    // Arrange
    let names: Vec<String> = (0..200).map(|number| format!("Further{number:04}")).collect();
    let next: Vec<[&str; 1]> = names.iter().skip(1).map(|name| [name.as_str()]).collect();
    let references: Vec<(&str, &[&str])> = names.iter().zip(&next).map(|(name, next)| (name.as_str(), &next[..])).collect();
    let shell = ReferenceShell::new(200, &references).expect("the shell can be set up");

    // Act
    shell.open("Further0199");
    shell.run(SEARCH_REFERENCES, &[("text", "Further00")]);
    let first = shell.rows();
    shell.run(SEARCH_REFERENCES, &[("text", "Sample")]);

    // Assert
    assert_eq!((first.len(), first.iter().filter(|row| row.contains('!')).count()), (100, 100));
    assert_eq!(shell.rows(), ["- Sample.Library", "- Sample.Listing", "- Sample.Standard"]);
}

/// Covers the edge case: a reference that closes a circle already can still be unchecked.
#[test]
fn dialog_when_a_reference_closes_a_circle_already_should_let_it_be_unchecked() {
    // Arrange
    let references: [(&str, &[&str]); 2] = [("Sample.Library", &["Sample.Standard"]), ("Sample.Standard", &["Sample.Library"])];
    let shell = ReferenceShell::new(0, &references).expect("the shell can be set up");
    shell.open("Sample.Library");
    let before = shell.rows();

    // Act
    shell.toggle("Sample.Standard");
    shell.run(CONFIRM_REFERENCES, &[]);

    // Assert
    assert_eq!(before, ["- Sample.Listing", "x Sample.Standard"]);
    assert_eq!(shell.text("Sample.Library"), project_text(&[]));
}

/// Covers REFS-012 and REFS-021: a reference that the file does not name itself is checked and disabled, and one that only a condition keeps away is checked.
#[test]
fn dialog_when_the_file_says_something_else_than_the_evaluation_should_follow_both() {
    // Arrange
    let shell = ReferenceShell::new(1, &[("Sample.Library", &["Sample.Standard"])]).expect("the shell can be set up");
    let text = "<Project><ItemGroup Condition=\"false\"><ProjectReference Include=\"../Further0000/Further0000.csproj\" /></ItemGroup></Project>";
    write_project(&shell.files.files.project_path("Sample.Library"), text).expect("the file can be written");

    // Act
    shell.open("Sample.Library");

    // Assert
    assert_eq!(shell.rows(), ["x Further0000", "- Sample.Listing", "x! Sample.Standard"]);
    let reason = shell.row_value("Sample.Standard", "reason");
    assert!(reason.as_str().unwrap_or_default().contains("is not named in Sample.Library.csproj itself"), "{reason}");
}

/// Covers the edge cases: a project that is not loaded is listed, and one whose file is missing only while it is referenced, so that it can be unchecked.
#[test]
fn dialog_when_files_are_missing_or_projects_not_loaded_should_list_what_can_be_changed() {
    // Arrange
    let shell = ReferenceShell::new(2, &[("Sample.Library", &["Further0001"])]).expect("the shell can be set up");
    for project in ["Further0000", "Further0001"] {
        fs::remove_file(shell.files.files.project_path(project)).expect("the file can be removed");
    }
    let unloaded = ReferenceShell::with_solution(r#"<Project Path="Sample.Library/Sample.Library.csproj" /><Project Path="Other/Other.csproj" />"#)
        .expect("the shell can be set up");
    write_project(&unloaded.files.files.path("Other/Other.csproj"), "<Project />").expect("the file can be written");

    // Act
    shell.open("Sample.Library");
    unloaded.open("Sample.Library");

    // Assert
    assert_eq!(shell.rows(), ["x Further0001", "- Sample.Listing", "- Sample.Standard"]);
    assert_eq!(unloaded.rows(), ["- Other"]);
}

/// Covers REFS-013: when the file cannot be written, the dialog stays, says why and keeps the checks.
#[test]
fn confirm_references_when_the_file_cannot_be_written_should_keep_the_dialog_and_say_why() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    shell.open("Sample.Library");
    shell.toggle("Sample.Standard");
    let path = shell.files.files.project_path("Sample.Library");
    fs::write(&path, "no project").expect("the file can be written");

    // Act
    shell.run(CONFIRM_REFERENCES, &[]);
    let failed = (shell.rows(), value(&shell, "message"));
    fs::write(&path, "<Project />").expect("the file can be written");
    shell.run(CONFIRM_REFERENCES, &[]);

    // Assert
    assert_eq!(failed.0, ["- Sample.Listing", "x Sample.Standard"]);
    let message = failed.1.as_str().unwrap_or_default();
    assert!(message.starts_with("Sample.Library.csproj cannot be read as a project file"), "{message}");
    assert_eq!(shell.files.results(), ["failed", "succeeded"]);
    assert_eq!((shell.dialog(), shell.referenced("Sample.Library")), (Value::Null, vec!["Sample.Standard".to_owned()]));
}

/// Covers the edge case: what another program wrote into the project file meanwhile stays.
#[test]
fn confirm_references_when_the_file_changed_meanwhile_should_change_the_new_content() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    shell.open("Sample.Library");
    shell.toggle("Sample.Standard");
    write_project(&shell.files.files.project_path("Sample.Library"), "<Project>\n  <!-- new -->\n  <PropertyGroup />\n</Project>\n")
        .expect("the file can be written");

    // Act
    shell.run(CONFIRM_REFERENCES, &[]);

    // Assert
    let text = shell.text("Sample.Library");
    assert!(text.contains("<!-- new -->") && text.contains("Sample.Standard.csproj"), "{text}");
}

/// Covers REFS-013 and FILEOP-094: OK asks about unsaved edits of the project file, and the dialog stays when the answer is Cancel.
#[test]
fn confirm_references_when_the_project_file_has_unsaved_edits_should_ask_and_stay_open_after_cancel() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let path = shell.path("Sample.Library");
    shell.run("file.open-file", &[("path", &path)]);
    shell.files.shell.edit(&path, "<Project>\n  <!-- edited -->\n</Project>\n");
    shell.open("Sample.Library");
    shell.toggle("Sample.Standard");
    let answer = |answer: &str| {
        let question = shell.files.shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
        let number = question.get("id").and_then(Value::as_u64).unwrap_or_default().to_string();
        shell.run("window.answer-question", &[("question", &number), ("answer", answer)]);
    };

    // Act
    let asked = shell.run(CONFIRM_REFERENCES, &[]);
    answer("cancel");
    let after_cancel = shell.rows();
    shell.run(CONFIRM_REFERENCES, &[]);
    answer("save");

    // Assert
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(after_cancel, ["- Sample.Listing", "x Sample.Standard"]);
    let text = shell.text("Sample.Library");
    assert!(text.contains("<!-- edited -->") && text.contains("Sample.Standard.csproj"), "{text}");
    assert_eq!(shell.dialog(), Value::Null);
}

/// Covers REFS-001: the dialog ends with the solution.
#[test]
fn dialog_when_the_solution_is_closed_should_close() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    shell.open("Sample.Library");
    let open = shell.dialog();

    // Act
    shell.run("file.close-solution", &[]);

    // Assert
    assert_ne!(open, Value::Null);
    assert_eq!(shell.dialog(), Value::Null);
}

/// Covers REFS-014 and LISTCOL-011: the columns are arranged by commands too, and "Name" stays the first.
#[test]
fn columns_when_commands_arrange_them_should_follow_and_keep_the_name_first() {
    // Arrange
    let mut shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let (_main, mut dialog) = open_window(&mut shell, "Sample.Library").expect("the dialog opens in a window of its own");
    let before = bounds_of(&mut dialog, "references-row-0-path-text");

    // Act
    let widened = shell.run("solution-explorer.set-reference-column-width", &[("column", "name"), ("width", "300")]);
    dialog.run_until_parked();
    let moved = shell.run("solution-explorer.move-reference-column", &[("column", "path"), ("before", "name")]);

    // Assert
    assert_eq!(widened, CommandOutcome::Completed);
    assert!(bounds_of(&mut dialog, "references-row-0-path-text").left() > before.left());
    assert!(matches!(moved, CommandOutcome::Failed { .. }), "{moved:?}");
    assert_eq!(value(&shell, "columns"), json!([{ "column": "name", "heading": "Name" }, { "column": "path", "heading": "Path" }]));
}

/// Covers REFS-002 and REFS-004: a click on the box turns it over and selects nothing, a click on the name selects, and the name stands beside the table.
#[test]
fn dialog_window_when_rows_are_clicked_should_check_by_the_box_and_select_by_the_rest() {
    // Arrange
    let mut shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let (_main, mut dialog) = open_window(&mut shell, "Sample.Library").expect("the dialog opens in a window of its own");

    // Act
    click(&mut dialog, "references-row-1-check");
    let after_the_box = (shell.rows(), value(&shell, "selectedReference"), dialog.debug_bounds("reference-name").is_some());
    click(&mut dialog, "references-row-1-name-text");
    let after_the_name = (shell.rows(), value(&shell, "selectedReference"));

    // Assert
    assert_eq!(after_the_box, (vec!["- Sample.Listing".to_owned(), "x Sample.Standard".to_owned()], Value::Null, false));
    assert_eq!(after_the_name, (after_the_box.0, json!(shell.path("Sample.Standard"))));
    let (name, table) = (bounds_of(&mut dialog, "reference-name"), bounds_of(&mut dialog, "reference-list"));
    assert!(name.left() > table.right());
}

/// Covers REFS-004, REFS-006 and REFS-014: the keys move the selection, Space checks, and Enter is OK.
#[test]
fn dialog_window_when_keys_are_pressed_should_select_check_and_confirm() {
    // Arrange
    let mut shell = ReferenceShell::new(1, &[]).expect("the shell can be set up");
    let (_main, mut dialog) = open_window(&mut shell, "Sample.Library").expect("the dialog opens in a window of its own");

    // Act
    dialog.simulate_keystrokes("home");
    let first = value(&shell, "selectedReference");
    dialog.simulate_keystrokes("space down down space up");
    let last = (shell.rows(), value(&shell, "selectedReference"));
    dialog.simulate_keystrokes("enter");
    shell.files.shell.context.run_until_parked();

    // Assert
    assert_eq!(first, json!(shell.path("Further0000")));
    assert_eq!(last, (vec!["x Further0000".to_owned(), "- Sample.Listing".to_owned(), "x Sample.Standard".to_owned()], json!(shell.path("Sample.Listing"))));
    assert_eq!(shell.referenced("Sample.Library"), ["Further0000", "Sample.Standard"]);
    assert_eq!(shell.files.shell.context.windows().len(), 1);
}

/// Covers REFS-005 and REFS-014: Ctrl+E goes to the search box, which searches with every key, the arrows move the selection from there, and the cross ends
/// the search.
#[test]
fn dialog_window_when_the_search_box_is_used_should_search_with_every_key() {
    // Arrange
    let mut shell = ReferenceShell::new(1, &[]).expect("the shell can be set up");
    let (_main, mut dialog) = open_window(&mut shell, "Sample.Library").expect("the dialog opens in a window of its own");

    // Act
    // The box takes text once it was painted with the focus, so the shortcut goes ahead.
    dialog.simulate_keystrokes("ctrl-e");
    dialog.simulate_keystrokes("s t a");
    let found = (value(&shell, "searchText"), shell.rows());
    dialog.simulate_keystrokes("down");
    let selected = value(&shell, "selectedReference");
    click(&mut dialog, "solution-explorer.search-references-clear");
    let cleared = (value(&shell, "searchText"), shell.rows().len());
    dialog.simulate_keystrokes("z z");
    dialog.run_until_parked();

    // Assert
    assert_eq!(found, (json!("sta"), vec!["- Sample.Standard".to_owned()]));
    assert_eq!(selected, json!(shell.path("Sample.Standard")));
    assert_eq!(cleared, (json!(""), 3));
    assert!(dialog.debug_bounds("references-message").is_some());
}

/// Covers REFS-006: Esc, the Cancel button and closing the window change nothing.
#[test]
fn dialog_window_when_it_is_cancelled_should_change_nothing() {
    for way in ["escape", "cancel", "close"] {
        // Arrange
        let mut shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
        let before = shell.text("Sample.Library");
        let (_main, mut dialog) = open_window(&mut shell, "Sample.Library").expect("the dialog opens in a window of its own");
        click(&mut dialog, "references-row-1-check");

        // Act
        match way {
            "escape" => dialog.simulate_keystrokes("escape"),
            "cancel" => click(&mut dialog, "dialog-button-Cancel"),
            _ => click(&mut dialog, "dialog-close"),
        }
        shell.files.shell.context.run_until_parked();

        // Assert
        assert_eq!((shell.dialog(), shell.text("Sample.Library")), (Value::Null, before), "case: {way}");
        assert_eq!(shell.files.shell.context.windows().len(), 1, "case: {way}");
    }
}

/// Covers REFS-002: Tab goes around the table, the search box and the buttons, and a focused button is pressed by Space.
#[test]
fn dialog_window_when_tab_is_pressed_should_go_around_its_controls() {
    // Arrange
    let mut shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let (_main, mut dialog) = open_window(&mut shell, "Sample.Library").expect("the dialog opens in a window of its own");

    // Act
    dialog.simulate_keystrokes("tab s shift-tab down");
    let searched = (value(&shell, "searchText"), value(&shell, "selectedReference"));
    dialog.simulate_keystrokes("tab tab right left right space");
    shell.files.shell.context.run_until_parked();

    // Assert
    assert_eq!(searched, (json!("s"), json!(shell.path("Sample.Listing"))));
    assert_eq!(shell.dialog(), Value::Null, "Cancel was pressed");
    assert_eq!(shell.files.operations().len(), 0);
}

/// Covers REFS-009: the tooltip of a disabled row says why, and a click on its box changes nothing.
#[test]
fn dialog_window_when_a_row_is_disabled_should_say_why_in_its_tooltip() {
    // Arrange
    let mut shell = ReferenceShell::new(0, &[("Sample.Standard", &["Sample.Library"])]).expect("the shell can be set up");
    let (_main, mut dialog) = open_window(&mut shell, "Sample.Library").expect("the dialog opens in a window of its own");
    let mut has_tooltip = |selector: &'static str| {
        point_at(&mut dialog, selector);
        dialog.executor().advance_clock(Duration::from_secs(1));
        dialog.run_until_parked();
        dialog.debug_bounds("tooltip").is_some()
    };

    // Act
    let tooltips = (has_tooltip("references-row-0-name-text"), has_tooltip("references-row-1-name-text"));
    let place = bounds_of(&mut dialog, "references-row-1-check").center();
    dialog.simulate_click(place, Modifiers::none());
    dialog.run_until_parked();

    // Assert
    assert_eq!(tooltips, (false, true));
    assert_eq!(shell.rows(), ["- Sample.Listing", "-! Sample.Standard"]);
}

/// Covers REFS-001: the command is there for a loaded project only.
#[test]
fn add_project_reference_when_other_nodes_are_selected_should_be_enabled_for_a_project_only() {
    // Arrange
    let shell = ReferenceShell::new(0, &[]).expect("the shell can be set up");
    let is_enabled = || shell.files.shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(ADD_PROJECT_REFERENCE)));

    // Act
    shell.run("solution-explorer.select-node", &[("node", &shell.files.key("Sample.Library/Models"))]);
    let in_a_project = is_enabled();
    let root = shell.files.shell.state().pointer("/rows/0/key").and_then(Value::as_str).unwrap_or_default().to_owned();
    shell.run("solution-explorer.select-node", &[("node", &root)]);
    let on_the_solution = is_enabled();

    // Assert
    assert_eq!((in_a_project, on_the_solution), (true, false));
}

/// Covers REFS-051 and REFS-052: an agent sees no name and no path of a project outside of its folders and cannot use it, and needs Delete Files only to take
/// a reference away.
#[test]
fn dialog_when_an_agent_uses_it_should_keep_to_its_folders_and_permissions() {
    // Arrange
    let elsewhere = TempDir::new().expect("a temporary folder can be created");
    let outside = elsewhere.path().join("Outside").join("Outside.csproj");
    write_project(&outside, "<Project />").expect("the file can be written");
    let outside_path = outside.to_string_lossy().into_owned();
    let solution = format!(
        r#"<Project Path="Sample.Library/Sample.Library.csproj" /><Project Path="Sample.Standard/Sample.Standard.csproj" /><Project Path="{outside_path}" />"#
    );
    let shell = ReferenceShell::with_solution(&solution).expect("the shell can be set up");
    shell.run_as_an_agent(ADD_PROJECT_REFERENCE, &[("node", &shell.files.key("Sample.Library"))]);

    // Act
    let read = shell.dialog_for_an_agent();
    let toggled = shell.run_as_an_agent(TOGGLE_REFERENCE, &[("project", &outside_path)]);
    let selected = shell.run_as_an_agent(SELECT_REFERENCE, &[("project", &outside_path)]);
    shell.run_as_an_agent(SEARCH_REFERENCES, &[("text", "Outs")]);
    let searched = shell.dialog_for_an_agent();
    shell.run_as_an_agent(SEARCH_REFERENCES, &[("text", "")]);
    shell.run_as_an_agent(TOGGLE_REFERENCE, &[("project", &shell.path("Sample.Standard"))]);
    let added = shell.run_as_an_agent(CONFIRM_REFERENCES, &[]);
    shell.open("Sample.Library");
    shell.toggle("Sample.Standard");
    let refused = shell.run_as_an_agent(CONFIRM_REFERENCES, &[]);
    let after_the_refusal = shell.referenced("Sample.Library");
    shell.run_as_an_agent_with(&[DELETE_FILES.name], CONFIRM_REFERENCES, &[]);

    // Assert
    assert_eq!(outline(&read), ["-! ?", "- Sample.Standard"]);
    assert!(!read.to_string().contains("Outside"), "{read}");
    for outcome in [toggled, selected] {
        assert_eq!(failed_message(&outcome), "This did not run. The file is outside the folders AI agents may use.");
    }
    assert_eq!((outline(&searched), searched.get("rowCount")), (Vec::new(), Some(&json!(0))), "a search does not tell what the project is called");
    assert!(matches!(added, CommandOutcome::Started { .. }), "{added:?}");
    assert!(failed_message(&refused).contains(DELETE_FILES.name), "{refused:?}");
    assert_eq!(after_the_refusal, ["Sample.Standard"]);
    assert_eq!(shell.referenced("Sample.Library"), Vec::<String>::new());
}

/// Covers REFS-052: a project outside that a person has checked is not added by an agent, and the way of a circle does not name it.
#[test]
fn dialog_when_a_project_outside_is_involved_should_not_let_an_agent_add_or_name_it() {
    // Arrange
    let elsewhere = TempDir::new().expect("a temporary folder can be created");
    let outside = elsewhere.path().join("Outside").join("Outside.csproj");
    write_project(&outside, "<Project />").expect("the file can be written");
    let solution = format!(r#"<Project Path="Sample.Library/Sample.Library.csproj" /><Project Path="{}" />"#, outside.to_string_lossy());
    let shell = ReferenceShell::with_solution(&solution).expect("the shell can be set up");
    shell.open("Sample.Library");
    shell.run(TOGGLE_REFERENCE, &[("project", &outside.to_string_lossy())]);

    // Act
    let outcome = shell.run_as_an_agent(CONFIRM_REFERENCES, &[]);

    // Assert
    assert_eq!(failed_message(&outcome), "This did not run. The file is outside the folders AI agents may use.");
    assert_eq!((shell.text("Sample.Library").contains("Outside"), shell.rows()), (false, vec!["x Outside".to_owned()]));
}
