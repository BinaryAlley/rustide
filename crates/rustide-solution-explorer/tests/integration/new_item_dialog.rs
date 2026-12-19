//! Integration tests for the dialog "Add New Item" (specs/solution-explorer/file-operations.md, FILEOP-020 to FILEOP-025): first by command and without a
//! window, as automation uses it, then with its keys and buttons in a window.

use std::fs;

use gpui::{KeyDownEvent, Keystroke, VisualTestContext};
use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::{
    file_shell::{CANCEL_NEW_ITEM, CONFIRM_NEW_ITEM, FileShell},
    search_shell::click,
};

/// Opens the main window, then the dialog for the node of `place` with `keys`, and returns the main window and the dialog's, if one opened.
fn open_windows(files: &mut FileShell, place: &str, keys: &str) -> (VisualTestContext, Option<VisualTestContext>) {
    files.shell.run("solution-explorer.select-node", &[("node", &files.key(place))]);
    let mut window = files.shell.open_window();
    window.simulate_keystrokes(keys);
    window.run_until_parked();
    let dialog = dialog_beside(files, &mut window);
    (window, dialog)
}

/// Opens the dialog with its shortcut in the main window `main` and returns its window, if one opened.
fn open_again(files: &FileShell, main: &mut VisualTestContext) -> Option<VisualTestContext> {
    main.simulate_keystrokes("ctrl-shift-a");
    main.run_until_parked();
    dialog_beside(files, main)
}

/// Returns the window that is open beside the main window `main`, once it has drawn.
fn dialog_beside(files: &FileShell, main: &mut VisualTestContext) -> Option<VisualTestContext> {
    let main_handle = main.update(|window, _| window.window_handle());
    let handle = files.shell.context.windows().into_iter().find(|handle| *handle != main_handle)?;
    let dialog = VisualTestContext::from_window(handle, &files.shell.context);
    dialog.run_until_parked();
    Some(dialog)
}

/// Returns the name in the dialog's box, `None` while the dialog is closed.
fn name_in(files: &FileShell) -> Option<String> {
    files.dialog().get("name").and_then(Value::as_str).map(str::to_owned)
}

/// Covers FILEOP-020, FILEOP-021, FILEOP-022 and FILEOP-214.
#[test]
fn add_new_item_when_no_name_is_given_should_open_the_dialog_with_a_free_name() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let before = files.dialog();
    for taken in ["Class1.cs", "Class2.cs", "Class4.cs"] {
        files.add("Sample.Library", taken);
    }

    // Act
    let outcome = files.open_dialog("Sample.Library");
    let at_the_top = files.dialog();
    files.shell.run(CANCEL_NEW_ITEM, &[]);
    files.open_dialog("Sample.Library/Models/Customer.cs");
    let in_a_folder = files.dialog();

    // Assert
    assert_eq!(before, Value::Null);
    assert!(!matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(at_the_top, json!({ "folder": "Sample.Library/", "name": "Class3.cs", "message": null, "isAddEnabled": true }));
    assert_eq!(in_a_folder, json!({ "folder": "Sample.Library/Models/", "name": "Class1.cs", "message": null, "isAddEnabled": true }));
    assert_eq!(files.results().len(), 3, "opening the dialog is no operation");
}

/// Covers FILEOP-010: where nothing could be added, no dialog asks for a name.
#[test]
fn add_new_item_when_the_project_lists_its_files_should_open_no_dialog() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");

    // Act
    let outcome = files.open_dialog("Sample.Listing");

    // Assert
    let message = "This would change Sample.Listing.csproj, which Rustide cannot do yet.".to_owned();
    assert_eq!(outcome, CommandOutcome::Failed { message });
    assert_eq!(files.dialog(), Value::Null);
}

/// Covers FILEOP-023, FILEOP-024, FILEOP-075 and the edge case "A new file would lie where the project leaves files out".
#[test]
fn set_new_item_name_when_the_name_changes_should_show_the_message_and_whether_it_can_be_added() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    files.open_dialog("Sample.Library/Models");
    let cases = [
        ("Order.cs", None, true),
        ("README", None, true),
        ("Data/Old/Order.cs", None, true),
        ("Data/", None, true),
        ("Order.cs, Line.cs", None, true),
        ("", None, false),
        ("   ", None, false),
        ("Customer.cs", Some("Customer.cs already exists here."), false),
        ("Order.cs, Customer.cs", Some("Customer.cs already exists here."), false),
        (".", Some("Enter a name."), false),
        ("..", Some("Only names and folders below this one are possible here."), false),
        ("C:\\Order.cs", Some("Only names and folders below this one are possible here."), false),
        ("Order.cs,,Line.cs", Some("A name is missing between two commas."), false),
        ("Order.cs, Order.cs", Some("Order.cs is in the list twice."), false),
        ("a*.cs", Some("A name cannot contain *."), false),
        ("Order.", Some("A name cannot end with a dot."), false),
        ("CON", Some("Windows reserves this name."), false),
        (".git", None, true),
        (".gitignore", None, true),
        (".git/config", Some("Sample.Library leaves this folder out."), false),
        ("Order.cs", None, true),
    ];

    for (name, message, can_add) in cases {
        // Act
        let outcome = files.type_name(name);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {name}");
        assert_eq!(name_in(&files).as_deref(), Some(name));
        assert_eq!(files.dialog_message(), (message.map(str::to_owned), can_add), "case: {name}");
    }
}

/// Covers FILEOP-025.
#[test]
fn confirm_new_item_when_the_name_is_good_should_make_the_file_and_close_the_dialog() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    files.open_dialog("Sample.Library/Models");
    files.type_name("Order.cs");

    // Act
    let outcome = files.shell.run(CONFIRM_NEW_ITEM, &[]);

    // Assert
    assert!(!matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert!(files.text("Sample.Library/Models/Order.cs").is_some());
    assert_eq!(files.dialog(), Value::Null);
    assert_eq!(files.shell.selected().as_deref(), Some("Order.cs"));
    assert_eq!(files.shell.opened(), ["Order.cs"]);
    assert_eq!(files.results(), ["succeeded"]);
}

/// Covers FILEOP-024: Add is disabled while there is a message.
#[test]
fn confirm_new_item_when_the_name_is_bad_should_do_nothing() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    files.open_dialog("Sample.Library/Models");
    let before = files.everything_on_disk();

    for name in ["Customer.cs", "", "a?.cs", "Order.cs, ../Line.cs"] {
        files.type_name(name);

        // Act
        let outcome = files.shell.run(CONFIRM_NEW_ITEM, &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {name}: {outcome:?}");
        assert_eq!(files.everything_on_disk(), before, "case: {name}");
        assert_eq!(name_in(&files).as_deref(), Some(name), "case: {name}: the dialog stays open");
    }
}

/// Covers FILEOP-003 and FILEOP-025: a file that appears after the name was checked is not replaced, and the dialog stays open with the reason.
#[test]
fn confirm_new_item_when_a_file_appeared_after_the_check_should_keep_it_and_the_dialog() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    files.open_dialog("Sample.Library/Models");
    files.type_name("Order.cs");
    fs::write(files.files.path("Sample.Library/Models/Order.cs"), "someone else's").expect("the file can be written");

    // Act
    files.shell.run(CONFIRM_NEW_ITEM, &[]);

    // Assert
    assert_eq!(files.text("Sample.Library/Models/Order.cs").as_deref(), Some("someone else's"));
    assert_eq!(files.dialog_message(), (Some("Order.cs already exists here.".to_owned()), false));
    assert_eq!(files.results(), ["failed"]);
    assert_eq!(files.shell.opened(), Vec::<String>::new());
}

/// Covers FILEOP-025 and FILEOP-180.
#[test]
fn confirm_new_item_when_the_folder_has_gone_should_show_the_reason_in_the_dialog() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    files.open_dialog("Sample.Library/Models");
    files.type_name("Order.cs");
    fs::remove_dir_all(files.files.path("Sample.Library/Models")).expect("the folder can be removed");

    // Act
    files.shell.run(CONFIRM_NEW_ITEM, &[]);

    // Assert
    let (message, _) = files.dialog_message();
    assert!(message.is_some_and(|message| message.contains("Order.cs")), "{}", files.dialog());
    assert_eq!(files.results(), ["failed"]);
}

#[test]
fn cancel_new_item_when_the_dialog_is_open_should_close_it_and_change_nothing() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let before = files.everything_on_disk();
    files.open_dialog("Sample.Library/Models");

    // Act
    let outcome = files.shell.run(CANCEL_NEW_ITEM, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(files.dialog(), Value::Null);
    assert_eq!(files.everything_on_disk(), before);
}

/// Covers FILEOP-210: the dialog's commands need the dialog.
#[test]
fn dialog_commands_when_it_is_closed_should_fail() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");

    // Act
    let outcomes = [files.type_name("Order.cs"), files.shell.run(CONFIRM_NEW_ITEM, &[]), files.shell.run(CANCEL_NEW_ITEM, &[])];

    // Assert
    assert!(outcomes.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{outcomes:?}");
}

#[test]
fn dialog_when_the_solution_is_closed_should_close() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    files.open_dialog("Sample.Library/Models");
    let open = files.dialog();

    // Act
    files.shell.run("file.close-solution", &[]);

    // Assert
    assert_ne!(open, Value::Null);
    assert_eq!(files.dialog(), Value::Null);
}

/// Covers FILEOP-020, FILEOP-022, FILEOP-025 and FILEOP-201: either shortcut opens the dialog, typing replaces the name but keeps the extension, Enter adds.
#[test]
fn dialog_window_when_a_name_is_typed_should_keep_the_extension_and_add_on_enter() {
    // Arrange
    for keys in ["ctrl-shift-a", "shift-f2"] {
        let mut files = FileShell::new().expect("the shell can be set up");
        let (_main, dialog) = open_windows(&mut files, "Sample.Library/Models", keys);
        let mut dialog = dialog.expect("the dialog opens in a window of its own");

        // Act
        dialog.simulate_keystrokes("shift-o r d e r");
        let typed = name_in(&files);
        dialog.simulate_keystrokes("enter");
        files.shell.context.run_until_parked();

        // Assert
        assert_eq!(typed.as_deref(), Some("Order.cs"), "case: {keys}");
        assert!(files.text("Sample.Library/Models/Order.cs").is_some(), "case: {keys}");
        assert_eq!(files.shell.context.windows().len(), 1, "case: {keys}: the dialog's window closed");
    }
}

/// Covers FILEOP-022: Esc first empties the box while it holds the name the dialog put there, and otherwise closes the dialog.
#[test]
fn dialog_window_when_escape_is_pressed_should_empty_the_first_name_and_then_close() {
    // Arrange
    let mut files = FileShell::new().expect("the shell can be set up");
    let (mut main, dialog) = open_windows(&mut files, "Sample.Library/Models", "ctrl-shift-a");
    let mut dialog = dialog.expect("the dialog opens in a window of its own");

    // Act
    dialog.simulate_keystrokes("escape");
    let after_one = (name_in(&files), files.dialog_message());
    dialog.simulate_keystrokes("escape");
    files.shell.context.run_until_parked();
    let after_two = name_in(&files);
    files.open_dialog("Sample.Library/Models");
    files.type_name("Order.cs");
    main.run_until_parked();
    dialog_beside(&files, &mut main).expect("the dialog opens again").simulate_keystrokes("escape");
    files.shell.context.run_until_parked();

    // Assert
    assert_eq!(after_one, (Some(String::new()), (None, false)));
    assert_eq!(after_two, None);
    assert_eq!(files.dialog(), Value::Null, "a typed name is not emptied first");
    assert_eq!(files.shell.context.windows().len(), 1);
}

/// Covers FILEOP-021 and AGENTS.md rule 30: the buttons, of which the one for the templates says that it does nothing yet.
#[test]
fn dialog_window_when_its_buttons_are_clicked_should_do_what_they_say() {
    // Arrange
    let mut files = FileShell::new().expect("the shell can be set up");
    let (_main, dialog) = open_windows(&mut files, "Sample.Library/Models", "ctrl-shift-a");
    let mut dialog = dialog.expect("the dialog opens in a window of its own");

    // Act
    click(&mut dialog, "dialog-button-Show All Templates");
    let after_templates = (files.shell.status(), name_in(&files));
    files.type_name("a?.cs");
    dialog.run_until_parked();
    click(&mut dialog, "dialog-button-Add");
    let after_disabled = name_in(&files);
    files.type_name("Order.cs");
    dialog.run_until_parked();
    click(&mut dialog, "dialog-button-Add");
    files.shell.context.run_until_parked();

    // Assert
    assert_eq!(after_templates, ("Show All Templates is not available in Rustide yet.".to_owned(), Some("Class1.cs".to_owned())));
    assert_eq!(after_disabled.as_deref(), Some("a?.cs"), "a disabled button does nothing");
    assert!(files.text("Sample.Library/Models/Order.cs").is_some());
    assert_eq!(files.dialog(), Value::Null);
}

/// Covers FILEOP-021, "the keys of Rustide's other dialogs" (QUESTION-025): Tab and Shift+Tab go around the controls, from the box at one end to Cancel at the
/// other, and Enter and Space press the focused button instead of the default one.
#[test]
fn dialog_window_when_tab_is_pressed_should_go_around_its_controls() {
    // Arrange
    for press in ["enter", "space"] {
        let mut files = FileShell::new().expect("the shell can be set up");
        let before = files.everything_on_disk();
        let (_main, dialog) = open_windows(&mut files, "Sample.Library/Models", "ctrl-shift-a");
        let mut dialog = dialog.expect("the dialog opens in a window of its own");

        // Act
        dialog.simulate_keystrokes("o r d e r shift-tab tab s");
        let back_in_the_box = name_in(&files);
        dialog.simulate_keystrokes("shift-tab x");
        let on_cancel = name_in(&files);
        dialog.simulate_keystrokes(press);
        files.shell.context.run_until_parked();

        // Assert
        assert_eq!(back_in_the_box.as_deref(), Some("orders.cs"), "case: {press}");
        assert_eq!(on_cancel.as_deref(), Some("orders.cs"), "case: {press}: what is typed on a button goes nowhere");
        assert_eq!(files.dialog(), Value::Null, "case: {press}");
        assert_eq!(files.everything_on_disk(), before, "case: {press}");
    }
}

/// Covers FILEOP-021 with QUESTION-026: the Enter that chose the menu row is still down when the dialog opens, and must not add the first name.
#[test]
fn dialog_window_when_enter_was_already_down_should_not_add() {
    // Arrange
    let mut files = FileShell::new().expect("the shell can be set up");
    let before = files.everything_on_disk();
    let (_main, dialog) = open_windows(&mut files, "Sample.Library/Models", "ctrl-shift-a");
    let mut dialog = dialog.expect("the dialog opens in a window of its own");
    let keystroke = Keystroke { key: "enter".to_owned(), ..Keystroke::default() };

    // Act
    dialog.simulate_event(KeyDownEvent { keystroke, is_held: true, prefer_character_input: false });
    files.shell.context.run_until_parked();

    // Assert
    assert_eq!(name_in(&files).as_deref(), Some("Class1.cs"));
    assert_eq!(files.everything_on_disk(), before);
}

/// Covers FILEOP-021, "as Rustide's other dialogs" (QUESTION-035): while the dialog is open, the main window takes no keys.
#[test]
fn dialog_window_when_it_is_open_should_keep_keys_from_the_main_window() {
    // Arrange
    let mut files = FileShell::new().expect("the shell can be set up");
    let (mut main, dialog) = open_windows(&mut files, "Sample.Library/Models", "ctrl-shift-a");
    let before = files.shell.selected();

    // Act
    main.simulate_keystrokes("down down");
    main.run_until_parked();
    let while_open = files.shell.selected();
    dialog.expect("the dialog opens in a window of its own").simulate_keystrokes("escape escape");
    files.shell.context.run_until_parked();
    main.simulate_keystrokes("down");
    main.run_until_parked();

    // Assert
    assert_eq!(before.as_deref(), Some("Models"));
    assert_eq!(while_open, before);
    assert_ne!(files.shell.selected(), before, "the tree has the keyboard again");
}

/// Covers FILEOP-021: closing the window, with its own button or as the operating system does, changes nothing, like its Cancel button.
#[test]
fn dialog_window_when_it_is_cancelled_or_closed_should_change_nothing() {
    // Arrange
    let mut files = FileShell::new().expect("the shell can be set up");
    let before = files.everything_on_disk();
    let (mut main, dialog) = open_windows(&mut files, "Sample.Library/Models", "ctrl-shift-a");

    // Act
    click(&mut dialog.expect("the dialog opens in a window of its own"), "dialog-button-Cancel");
    files.shell.context.run_until_parked();
    let after_cancel = files.dialog();
    let mut again = open_again(&files, &mut main).expect("the dialog opens again");
    click(&mut again, "dialog-close");
    files.shell.context.run_until_parked();
    let after_its_close_button = files.dialog();
    let mut last = open_again(&files, &mut main).expect("the dialog opens again");
    last.simulate_close();
    files.shell.context.run_until_parked();

    // Assert
    assert_eq!([after_cancel, after_its_close_button, files.dialog()], [Value::Null, Value::Null, Value::Null]);
    assert_eq!(files.shell.context.windows().len(), 1);
    assert_eq!(files.everything_on_disk(), before);
}

/// Covers FILEOP-020: with the focus in a document, its file's folder in the tree counts, not the selected node.
#[test]
fn dialog_window_when_a_document_has_the_focus_should_be_for_the_documents_folder() {
    // Arrange
    let mut files = FileShell::new().expect("the shell can be set up");
    let mut window = files.shell.open_window();
    files.shell.run("solution-explorer.select-node", &[("node", &files.key("Sample.Library/Services/OrderService.cs"))]);
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    files.shell.run("solution-explorer.select-node", &[("node", &files.key("Sample.Standard"))]);

    // Act
    window.simulate_keystrokes("ctrl-shift-a");
    window.run_until_parked();

    // Assert
    assert_eq!(files.dialog().get("folder"), Some(&json!("Sample.Library/Services/")), "{}", files.dialog());
}
