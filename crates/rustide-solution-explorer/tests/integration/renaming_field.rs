//! Integration tests for the field in which the name of a file or folder is edited in the tree (specs/solution-explorer/file-operations.md, FILEOP-030,
//! FILEOP-070 to FILEOP-073, FILEOP-077, FILEOP-084 to FILEOP-086, FILEOP-210, FILEOP-212 and FILEOP-214).

use std::fs;

use gpui::{App, Modifiers, MouseButton, ScrollDelta, ScrollEvent, VisualTestContext, point, px, size};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{
    CommandDispatcher, RENAME_AND_MOVE_FILES, StateRegistry,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
    to_color,
};
use rustide_workspace::fixtures::SampleSolutionFolder;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    file_shell::{ADD_NEW_FOLDER, ADD_NEW_ITEM, FileShell},
    reference_shell::ReferenceShell,
    search_shell::{Focus, SearchShell, bounds_of, click, look_of, row_selector},
};

/// The command that opens the field.
const RENAME: &str = "solution-explorer.rename";

/// The command that types in the field.
const SET_RENAME_TEXT: &str = "solution-explorer.set-rename-text";

/// The command of Enter in the field.
const CONFIRM_RENAME: &str = "solution-explorer.confirm-rename";

/// The command of Esc in the field.
const CANCEL_RENAME: &str = "solution-explorer.cancel-rename";

/// The file that most of these tests rename.
const CUSTOMER: &str = "Sample.Library/Models/Customer.cs";

/// The same file with the name that these tests give it.
const CLIENT: &str = "Sample.Library/Models/Client.cs";

/// The debug selector of the field.
const FIELD: &str = "tree-name-field";

/// The debug selector of the box below the field.
const MESSAGE: &str = "tree-name-field-message";

/// The focus while the field has it: it is inside the Solution Explorer and not the tree's, as that of the search box.
const FIELD_FOCUS: Focus = Focus::SearchBox;

/// Returns the name being edited, as the state of the tree tells it.
fn edited(shell: &SearchShell) -> Value {
    shell.state().get("editedName").cloned().unwrap_or_default()
}

/// Returns the text of the field, as the state of the tree tells it.
fn text_of(shell: &SearchShell) -> Value {
    edited(shell).get("text").cloned().unwrap_or_default()
}

/// Returns the shell in a window with the field open on the name of [`CUSTOMER`], as F2 opens it.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with_field() -> Result<(FileShell, VisualTestContext), String> {
    let mut files = FileShell::new()?;
    let mut window = files.shell.open_window();
    files.shell.run("solution-explorer.select-node", &[("node", &files.key(CUSTOMER))]);
    window.simulate_keystrokes("f2");
    window.run_until_parked();
    Ok((files, window))
}

/// Presses `keys` in `window` and lets what follows happen.
fn press(window: &mut VisualTestContext, keys: &str) {
    window.simulate_keystrokes(keys);
    window.run_until_parked();
}

/// Types `text` in `window` and lets what follows happen.
fn type_text(window: &mut VisualTestContext, text: &str) {
    window.simulate_input(text);
    window.run_until_parked();
}

/// Runs the command `id` with `pairs` as an agent that may rename when it `may_rename`, and lets what it started finish.
fn run_as_an_agent(shell: &SearchShell, may_rename: bool, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    let outcome = shell.context.update(|app| {
        switch_mcp(app, true);
        if may_rename {
            switch_agent_permissions_on(app, &[RENAME_AND_MOVE_FILES.name]);
        } else {
            switch_agent_permissions_off(app, &[RENAME_AND_MOVE_FILES.name]);
        }
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app))
    });
    shell.context.run_until_parked();
    outcome
}

/// Returns the index of the first row whose text is `text`, or one that no row has.
fn row_of(shell: &SearchShell, text: &str) -> usize {
    shell.rows().iter().position(|row| row.trim() == text).unwrap_or(usize::MAX)
}

/// Covers FILEOP-070, FILEOP-210 and FILEOP-214: without a name the command opens the field, also without a window, and the state tells of it. Nothing changes
/// on the disk.
#[test]
fn rename_when_no_name_is_given_should_have_the_name_edited_in_the_tree() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let before = files.everything_on_disk();
    let closed = edited(&files.shell);

    // Act
    let outcome = files.shell.run(RENAME, &[("node", &files.key(CUSTOMER))]);

    // Assert
    assert_eq!(closed, Value::Null);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(edited(&files.shell), json!({ "node": files.key(CUSTOMER), "text": "Customer.cs", "message": null }));
    assert_eq!(files.shell.selected().as_deref(), Some("Customer.cs"), "its row can be seen");
    assert_eq!((files.everything_on_disk(), files.results()), (before, Vec::new()));
}

/// Covers FILEOP-210 and FILEOP-072: the commands do what typing and Enter do.
#[test]
fn confirm_rename_when_the_text_is_a_good_name_should_rename_and_close_the_field() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    files.shell.run(RENAME, &[("node", &files.key(CUSTOMER))]);

    // Act
    let set = files.shell.run(SET_RENAME_TEXT, &[("text", "Client.cs")]);
    let text = text_of(&files.shell);
    let confirmed = files.shell.run(CONFIRM_RENAME, &[]);

    // Assert
    assert_eq!((set, text), (CommandOutcome::Completed, json!("Client.cs")));
    assert!(matches!(confirmed, CommandOutcome::Started { .. }), "{confirmed:?}");
    assert_eq!(edited(&files.shell), Value::Null);
    assert!(files.path_exists(CLIENT) && !files.path_exists(CUSTOMER));
    assert_eq!(files.shell.selected().as_deref(), Some("Client.cs"));
}

/// Covers FILEOP-073 to FILEOP-075 and FILEOP-214: a name that cannot be used keeps the field open with the reason, until the text changes.
#[test]
fn confirm_rename_when_the_name_cannot_be_used_should_keep_the_field_open_with_the_reason_until_the_text_changes() {
    for (name, expected) in [("", "Enter a name."), ("Cli?ent.cs", "A name cannot contain ?."), ("Client.", "A name cannot end with a dot.")] {
        // Arrange
        let files = FileShell::new().expect("the shell can be set up");
        let before = files.everything_on_disk();
        files.shell.run(RENAME, &[("node", &files.key(CUSTOMER))]);
        files.shell.run(SET_RENAME_TEXT, &[("text", name)]);

        // Act
        let outcome = files.shell.run(CONFIRM_RENAME, &[]);
        let refused = edited(&files.shell);
        files.shell.run(SET_RENAME_TEXT, &[("text", "Other.cs")]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Failed { message: expected.to_owned() }, "{name}");
        assert_eq!(refused, json!({ "node": files.key(CUSTOMER), "text": name, "message": expected }), "{name}");
        assert_eq!(edited(&files.shell).get("message"), Some(&Value::Null), "{name}");
        assert_eq!((files.everything_on_disk(), files.results()), (before, Vec::new()), "{name}");
    }
}

/// Covers FILEOP-072: the same name changes nothing, and neither does cancelling. Both close the field.
#[test]
fn confirm_and_cancel_when_nothing_is_to_change_should_close_the_field_and_leave_the_disk() {
    for (text, command) in [("Customer.cs", CONFIRM_RENAME), ("Client.cs", CANCEL_RENAME)] {
        // Arrange
        let files = FileShell::new().expect("the shell can be set up");
        let before = files.everything_on_disk();
        files.shell.run(RENAME, &[("node", &files.key(CUSTOMER))]);
        files.shell.run(SET_RENAME_TEXT, &[("text", text)]);

        // Act
        let outcome = files.shell.run(command, &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert_eq!(edited(&files.shell), Value::Null, "{command}");
        assert_eq!((files.everything_on_disk(), files.results()), (before, Vec::new()), "{command}");
    }
}

/// Covers FILEOP-210: the commands of the field do nothing while there is none, and are disabled.
#[test]
fn field_commands_when_no_name_is_edited_should_fail_and_be_disabled() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");

    for (command, arguments) in [(SET_RENAME_TEXT, vec![("text", "Client.cs")]), (CONFIRM_RENAME, Vec::new()), (CANCEL_RENAME, Vec::new())] {
        // Act
        let outcome = files.shell.run(command, &arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command}: {outcome:?}");
        assert!(!files.shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(command))), "{command}");
    }
}

/// Covers FILEOP-070 to FILEOP-072 and FILEOP-085: F2 opens the field in the row with the name without its extension selected, Enter renames, and the tree has
/// the keyboard again.
#[test]
fn simulate_keystrokes_when_a_name_is_typed_after_f2_should_rename_on_enter() {
    // Arrange
    let (files, mut window) = shell_with_field().expect("the shell can be set up");
    let row = bounds_of(&mut window, row_selector(row_of(&files.shell, "Customer.cs")));
    let field = bounds_of(&mut window, FIELD);
    let focus = files.shell.focus(&mut window);

    // Act
    type_text(&mut window, "Client");
    let typed = text_of(&files.shell);
    press(&mut window, "enter");

    // Assert
    assert_eq!(focus, FIELD_FOCUS);
    assert!(row.contains(&field.center()) && field.size.width < row.size.width, "{field:?} in {row:?}");
    assert_eq!(typed, json!("Client.cs"));
    assert!(files.path_exists(CLIENT) && !files.path_exists(CUSTOMER));
    assert_eq!(window.debug_bounds(FIELD), None);
    assert_eq!(files.shell.focus(&mut window), Focus::Tree);
}

/// Covers FILEOP-070: the field is as wide as its text needs, so it grows with it.
#[test]
fn simulate_input_when_the_name_gets_longer_should_widen_the_field() {
    // Arrange
    let (_files, mut window) = shell_with_field().expect("the shell can be set up");
    let before = bounds_of(&mut window, FIELD);

    // Act
    type_text(&mut window, "CustomerWithMore");

    // Assert
    let after = bounds_of(&mut window, FIELD);
    assert_eq!(after.origin, before.origin);
    assert!(after.size.width > before.size.width, "{after:?} is wider than {before:?}");
}

/// Covers FILEOP-071: all of the name of a folder is selected at first, also after a dot.
#[test]
fn simulate_input_when_a_folder_is_renamed_should_replace_its_whole_name() {
    // Arrange
    let mut files = FileShell::new().expect("the shell can be set up");
    files.shell.run(ADD_NEW_FOLDER, &[("node", &files.key("Sample.Library")), ("name", "Version.One")]);
    let mut window = files.shell.open_window();
    files.shell.run(RENAME, &[("node", &files.key("Sample.Library/Version.One"))]);
    window.run_until_parked();

    // Act
    type_text(&mut window, "Two");

    // Assert
    assert_eq!(text_of(&files.shell), json!("Two"));
}

/// Covers FILEOP-072 and FILEOP-085: Esc keeps the old name and gives the keyboard to the tree.
#[test]
fn simulate_keystrokes_when_escape_is_pressed_in_the_field_should_keep_the_old_name() {
    // Arrange
    let (files, mut window) = shell_with_field().expect("the shell can be set up");
    type_text(&mut window, "Client");

    // Act
    press(&mut window, "escape");

    // Assert
    assert_eq!((edited(&files.shell), window.debug_bounds(FIELD)), (Value::Null, None));
    assert!(files.path_exists(CUSTOMER) && files.results().is_empty());
    assert_eq!(files.shell.focus(&mut window), Focus::Tree);
}

/// Covers FILEOP-073 and THEMEDARK-283: Enter with a name that cannot be used keeps the field and the focus, with the warning border and a box with the reason
/// below it, which go with the next key.
#[test]
fn simulate_keystrokes_when_the_name_cannot_be_used_should_show_the_reason_below_the_field_until_the_text_changes() {
    // Arrange
    let (files, mut window) = shell_with_field().expect("the shell can be set up");
    let colors = Theme::dark().colors;
    let usual = look_of(&mut window, FIELD);
    type_text(&mut window, "Cli?ent");

    // Act
    press(&mut window, "enter");
    let (field, message) = (bounds_of(&mut window, FIELD), bounds_of(&mut window, MESSAGE));
    let refused = look_of(&mut window, FIELD);
    let focus = files.shell.focus(&mut window);
    type_text(&mut window, "s");

    // Assert
    assert_eq!(usual.border, Some(to_color(colors.focus_outline)));
    assert_eq!(refused.border, Some(to_color(colors.options_wrong_input_border)));
    assert!(message.top() >= field.center().y && message.left() < field.right(), "{message:?} is below {field:?}");
    assert_eq!(focus, FIELD_FOCUS);
    assert_eq!(window.debug_bounds(MESSAGE), None);
    assert_eq!(look_of(&mut window, FIELD).border, usual.border);
    assert!(files.path_exists(CUSTOMER) && files.results().is_empty());
}

/// Covers FILEOP-072: a click on another row leaves the field, which renames when the name is good, and otherwise keeps the old one with the reason in the
/// status bar.
#[test]
fn simulate_click_when_another_row_is_clicked_should_rename_only_if_the_name_is_good() {
    for (typed, is_good) in [("Client", true), ("Cli?ent", false)] {
        // Arrange
        let (files, mut window) = shell_with_field().expect("the shell can be set up");
        type_text(&mut window, typed);

        // Act
        click(&mut window, row_selector(0));

        // Assert
        assert_eq!((edited(&files.shell), window.debug_bounds(FIELD)), (Value::Null, None), "{typed}");
        assert_eq!((files.path_exists(CLIENT), files.path_exists(CUSTOMER)), (is_good, !is_good), "{typed}");
        assert_eq!(files.shell.status().contains("A name cannot contain ?."), !is_good, "{typed}: {}", files.shell.status());
        assert_eq!(files.shell.focus(&mut window), Focus::Tree, "{typed}");
    }
}

/// Covers FILEOP-084: a press in the field is the field's own, and does nothing to the row: neither a double click nor the right button.
#[test]
fn simulate_click_when_the_field_is_clicked_should_leave_it_open_and_do_nothing_to_the_row() {
    // Arrange
    let (files, mut window) = shell_with_field().expect("the shell can be set up");
    let middle = bounds_of(&mut window, FIELD).center();
    let opened = files.shell.opened();

    // Act
    click(&mut window, FIELD);
    click(&mut window, FIELD);
    window.simulate_mouse_down(middle, MouseButton::Right, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(text_of(&files.shell), json!("Customer.cs"));
    assert_eq!(files.shell.state().get("isContextMenuOpen"), Some(&json!(false)));
    assert_eq!(files.shell.opened(), opened);
}

/// Covers FILEOP-084 and FILEOP-070 with UNDOREDO-012: the keys of the tree move the caret in the field, and Ctrl+Z undoes what was typed there.
#[test]
fn simulate_keystrokes_when_keys_of_the_tree_are_pressed_in_the_field_should_act_on_the_field_only() {
    // Arrange
    let (files, mut window) = shell_with_field().expect("the shell can be set up");
    let rows = files.shell.rows();
    let typed = "Client";
    type_text(&mut window, typed);

    // Act
    for _ in typed.chars() {
        press(&mut window, "ctrl-z");
    }
    let undone = text_of(&files.shell);
    press(&mut window, "home down left up delete");

    // Assert
    assert_eq!(undone, json!("Customer.cs"));
    assert_eq!(text_of(&files.shell).as_str().map(str::len), Some("Customer.cs".len() - 1), "Delete is the field's");
    assert_eq!((files.shell.rows(), files.shell.selected().as_deref()), (rows, Some("Customer.cs")));
    assert_eq!(files.shell.focus(&mut window), FIELD_FOCUS);
}

/// Covers FILEOP-084: when the tree gets another row above it, the field keeps its text and the keyboard and goes on in the new row of its item.
#[test]
fn show_tree_when_the_tree_changes_should_keep_the_field_with_its_text_and_focus() {
    // Arrange
    let (files, mut window) = shell_with_field().expect("the shell can be set up");
    type_text(&mut window, "Client");
    let before = row_of(&files.shell, "Customer.cs");

    // Act
    fs::create_dir_all(files.files.path("Sample.Library/Before")).expect("the folder can be created");
    files.shell.solution.clone().update(&mut files.shell.context.clone(), |service, context| {
        service.add_items(&[], &[files.files.path("Sample.Library/Before")], context);
    });
    window.run_until_parked();

    // Assert
    let after = row_of(&files.shell, "Customer.cs");
    assert!(after > before, "the new folder is above it: {:?}", files.shell.rows());
    assert_eq!(text_of(&files.shell), json!("Client.cs"));
    assert!(bounds_of(&mut window, row_selector(after)).contains(&bounds_of(&mut window, FIELD).center()));
    assert_eq!(files.shell.focus(&mut window), FIELD_FOCUS);
}

/// Covers FILEOP-084: when the item has no row any more, because its folder is collapsed or a search leaves it out, the field closes with the old name.
#[test]
fn refresh_rows_when_the_item_has_no_row_any_more_should_close_the_field_with_the_old_name() {
    let cases = [("solution-explorer.collapse-node", ("node", "Sample.Library/Models")), ("solution-explorer.search-for", ("text", "readme"))];
    for (command, (name, value)) in cases {
        // Arrange
        let files = FileShell::new().expect("the shell can be set up");
        files.shell.run(RENAME, &[("node", &files.key(CUSTOMER))]);
        files.shell.run(SET_RENAME_TEXT, &[("text", "Client.cs")]);
        let argument = if name == "node" { files.key(value) } else { value.to_owned() };

        // Act
        files.shell.run(command, &[(name, &argument)]);

        // Assert
        assert_eq!(edited(&files.shell), Value::Null, "{command}");
        assert!(files.path_exists(CUSTOMER) && files.results().is_empty(), "{command}");
    }
}

/// Covers FILEOP-084: scrolled out of view the field keeps the keyboard, and typing brings its row back.
#[test]
fn simulate_input_when_the_row_was_scrolled_out_of_view_should_still_type_and_bring_the_row_back() {
    // Arrange
    let mut shell = SearchShell::with_solution().expect("the shell can be set up");
    let names: Vec<String> = (0..100).map(|index| format!("Invoice{index:03}.cs")).collect();
    shell.load.evaluate_project_with("Sample.Library", &names.iter().map(String::as_str).collect::<Vec<_>>());
    let mut window = shell.open_window();
    window.simulate_resize(size(px(900.0), px(500.0)));
    shell.run_on("solution-explorer.expand-node", "Sample.Library");
    shell.run_on(RENAME, "Invoice001.cs");
    window.run_until_parked();
    let position = bounds_of(&mut window, FIELD).center();

    // Act
    window.simulate_event(ScrollEvent { position, delta: ScrollDelta::Pixels(point(px(0.0), px(-1_000.0))), ..ScrollEvent::default() });
    window.run_until_parked();
    let (is_seen, focus) = (window.debug_bounds(FIELD).is_some(), shell.focus(&mut window));
    type_text(&mut window, "Bill");

    // Assert
    assert_eq!((is_seen, focus), (false, FIELD_FOCUS));
    assert_eq!(text_of(&shell), json!("Bill.cs"));
    assert!(window.debug_bounds(FIELD).is_some(), "the row is in view again");
    assert_eq!(shell.focus(&mut window), FIELD_FOCUS);
}

/// Covers FILEOP-085: a rename that the disk refuses after Enter leaves no field and the old name, and the status bar says why.
#[test]
fn simulate_keystrokes_when_the_disk_has_something_with_the_name_should_close_the_field_and_say_why() {
    // Arrange
    let (files, mut window) = shell_with_field().expect("the shell can be set up");
    fs::write(files.files.path(CLIENT), "class Client;").expect("the file can be written");
    type_text(&mut window, "Client");

    // Act
    press(&mut window, "enter");

    // Assert
    assert_eq!((edited(&files.shell), files.results()), (Value::Null, vec!["failed".to_owned()]));
    assert_eq!(files.shell.status(), "Client.cs already exists here.");
    assert_eq!(files.text(CLIENT).as_deref(), Some("class Client;"));
    assert!(files.path_exists(CUSTOMER));
}

/// Covers FILEOP-077: another extension is allowed without a question, and the file has the same contents and is selected under its new name.
#[test]
fn confirm_rename_when_only_the_extension_changes_should_rename_without_asking() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let contents = files.text(CUSTOMER);
    files.shell.run(RENAME, &[("node", &files.key(CUSTOMER))]);
    files.shell.run(SET_RENAME_TEXT, &[("text", "Customer.txt")]);

    // Act
    let outcome = files.shell.run(CONFIRM_RENAME, &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "nothing is asked: {outcome:?}");
    assert_eq!((files.text("Sample.Library/Models/Customer.txt"), files.text(CUSTOMER)), (contents, None));
    assert_eq!(files.shell.selected().as_deref(), Some("Customer.txt"));
    assert_eq!(files.results(), ["succeeded"]);
}

/// Covers FILEOP-030: New Folder without a name edits the name of what it made, and Esc keeps the first one. With a name nothing is edited.
#[test]
fn add_new_folder_when_no_name_is_given_should_edit_the_name_of_the_new_folder() {
    // Arrange
    let mut files = FileShell::new().expect("the shell can be set up");
    let mut window = files.shell.open_window();
    let library = files.key("Sample.Library");

    // Act
    files.shell.run(ADD_NEW_FOLDER, &[("node", &library)]);
    window.run_until_parked();
    let (first, focus) = (edited(&files.shell), files.shell.focus(&mut window));
    press(&mut window, "escape");
    files.shell.run(ADD_NEW_FOLDER, &[("node", &library)]);
    window.run_until_parked();
    type_text(&mut window, "Entities");
    press(&mut window, "enter");
    files.shell.run(ADD_NEW_FOLDER, &[("node", &library), ("name", "Given")]);

    // Assert
    assert_eq!(first, json!({ "node": files.key("Sample.Library/NewFolder1"), "text": "NewFolder1", "message": null }));
    assert_eq!(focus, FIELD_FOCUS);
    assert!(["NewFolder1", "Entities", "Given"].iter().all(|name| files.path_exists(&format!("Sample.Library/{name}"))));
    assert!(!files.path_exists("Sample.Library/NewFolder2"), "it has the name that was typed");
    assert_eq!(edited(&files.shell), Value::Null, "a folder that got its name from the command is not edited");
}

/// Covers FILEOP-030 and FILEOP-084: a new folder that an agent made is not edited, and neither is one that is ready while another name is.
#[test]
fn add_new_folder_when_an_agent_makes_it_or_a_name_is_edited_should_not_begin_to_edit_its_name() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    let library = files.key("Sample.Library");

    // Act
    run_as_an_agent(&files.shell, false, ADD_NEW_FOLDER, &[("node", &library)]);
    let after_agent = edited(&files.shell);
    files.shell.run(RENAME, &[("node", &files.key(CUSTOMER))]);
    files.shell.run(ADD_NEW_FOLDER, &[("node", &library)]);

    // Assert
    assert!(files.path_exists("Sample.Library/NewFolder1") && files.path_exists("Sample.Library/NewFolder2"));
    assert_eq!(after_agent, Value::Null);
    assert_eq!(edited(&files.shell).get("node"), Some(&json!(files.key(CUSTOMER))));
}

/// Covers FILEOP-210 and FILEOP-211: an agent needs Rename and Move Files to confirm a name, also when a person opened the field; to type and to cancel it
/// needs nothing.
#[test]
fn confirm_rename_when_an_agent_has_no_permission_should_be_refused_and_keep_the_field() {
    // Arrange
    let files = FileShell::new().expect("the shell can be set up");
    files.shell.run(RENAME, &[("node", &files.key(CUSTOMER))]);

    // Act
    let set = run_as_an_agent(&files.shell, false, SET_RENAME_TEXT, &[("text", "Client.cs")]);
    let refused = run_as_an_agent(&files.shell, false, CONFIRM_RENAME, &[]);
    let kept = edited(&files.shell);
    let confirmed = run_as_an_agent(&files.shell, true, CONFIRM_RENAME, &[]);

    // Assert
    assert_eq!(set, CommandOutcome::Completed);
    assert!(matches!(&refused, CommandOutcome::Failed { message } if message.contains(RENAME_AND_MOVE_FILES.name)), "{refused:?}");
    assert_eq!((kept.get("text"), kept.get("message")), (Some(&json!("Client.cs")), Some(&Value::Null)));
    assert!(matches!(confirmed, CommandOutcome::Started { .. }), "{confirmed:?}");
    assert!(files.path_exists(CLIENT));
}

/// Covers FILEOP-086: a text that an agent put into a person's field renames nothing when the person leaves the field, but does with Enter.
#[test]
fn simulate_click_when_an_agent_changed_the_text_last_should_keep_the_old_name() {
    for is_confirmed in [false, true] {
        // Arrange
        let (files, mut window) = shell_with_field().expect("the shell can be set up");
        run_as_an_agent(&files.shell, false, SET_RENAME_TEXT, &[("text", "Client.cs")]);
        window.run_until_parked();

        // Act
        if is_confirmed {
            press(&mut window, "enter");
        } else {
            click(&mut window, row_selector(0));
        }

        // Assert
        assert_eq!(edited(&files.shell), Value::Null, "confirmed: {is_confirmed}");
        assert_eq!((files.path_exists(CLIENT), files.path_exists(CUSTOMER)), (is_confirmed, !is_confirmed), "confirmed: {is_confirmed}");
    }
}

/// Covers FILEOP-086: an agent that opens a field takes the keyboard from nobody and the field stays while a person clicks elsewhere, and it cannot begin to
/// edit another name while a person edits one.
#[test]
fn rename_when_an_agent_opens_the_field_should_leave_the_focus_and_a_persons_field_alone() {
    // Arrange
    let mut files = FileShell::new().expect("the shell can be set up");
    let mut window = files.shell.open_window();

    // Act
    let opened = run_as_an_agent(&files.shell, true, RENAME, &[("node", &files.key(CUSTOMER))]);
    window.run_until_parked();
    let focus = files.shell.focus(&mut window);
    click(&mut window, row_selector(0));
    let after_click = text_of(&files.shell);
    files.shell.run(RENAME, &[("node", &files.key(CUSTOMER))]);
    let second = run_as_an_agent(&files.shell, true, RENAME, &[("node", &files.key("Sample.Library/Models"))]);

    // Assert
    assert_eq!((opened, focus), (CommandOutcome::Completed, Focus::Tree));
    assert_eq!(after_click, json!("Customer.cs"));
    assert!(matches!(second, CommandOutcome::Failed { .. }), "{second:?}");
    assert_eq!(edited(&files.shell).get("node"), Some(&json!(files.key(CUSTOMER))));
}

/// Covers FILEOP-212 and FILEOP-214 with FILEOP-217: while a person edits the name of a file outside of the agent's folders, the agent reads only that a name
/// is edited, and can neither type nor confirm.
#[test]
fn state_when_a_person_edits_a_name_outside_should_tell_an_agent_neither_the_node_nor_the_text() {
    // Arrange
    let elsewhere = TempDir::new().expect("a temporary folder can be created");
    let secret = elsewhere.path().join("Zanzibar").join("Zanzibar.csproj");
    let projects = |files: &SampleSolutionFolder| Ok(vec![(files.project_path("Sample.Library"), Vec::new()), (secret.clone(), Vec::new())]);
    let shell = ReferenceShell::with_projects(projects).expect("the shell can be set up");
    let node = format!("project|{}", secret.to_string_lossy());
    shell.run(ADD_NEW_ITEM, &[("node", &node), ("name", "Quagga.cs")]);
    shell.run(RENAME, &[("node", &format!("{node}/Quagga.cs"))]);

    // Act
    let read = |app: &mut App| StateRegistry::read(app, "solution-explorer.tree").unwrap_or_default();
    let told = shell.files.shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), read));
    let typed = run_as_an_agent(&shell.files.shell, true, SET_RENAME_TEXT, &[("text", "Other.cs")]);
    let confirmed = run_as_an_agent(&shell.files.shell, true, CONFIRM_RENAME, &[]);

    // Assert
    assert_eq!(told.get("editedName"), Some(&json!({ "node": null, "text": null, "message": null })));
    for outcome in [&typed, &confirmed] {
        assert!(matches!(outcome, CommandOutcome::Failed { message } if !message.contains("Quagga")), "{outcome:?}");
    }
    let edited_name = edited(&shell.files.shell);
    assert_eq!((edited_name.get("text"), edited_name.get("message")), (Some(&json!("Quagga.cs")), Some(&Value::Null)), "a person reads all of it");
}
