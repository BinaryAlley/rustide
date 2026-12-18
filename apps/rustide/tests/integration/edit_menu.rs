//! Integration tests for the Edit menu: its rows, when they are enabled and what they act on (MENUBAR-028 to MENUBAR-032).

use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::edit_shell::{EditShell, Place};

/// What a row of a menu is expected to show.
#[derive(Debug, PartialEq, Eq)]
enum Row {
    /// A row that runs the command with this identifier: its label, shortcut and icon.
    Runs(&'static str, &'static str, Option<&'static str>, Option<&'static str>),
    /// A red row whose command does nothing yet: its label, shortcut and icon.
    Red(&'static str, Option<&'static str>, Option<&'static str>),
    /// A submenu: its label, and whether something in it works.
    Submenu(&'static str, bool),
    /// A separator line.
    Line,
}

/// The rows of the Edit menu (MENUBAR-028).
const EDIT_ROWS: [Row; 29] = [
    Row::Submenu("Go To", false),
    Row::Submenu("Find and Replace", false),
    Row::Red("Go To Base", Some("Alt+Home"), None),
    Row::Line,
    Row::Runs("edit.undo", "Undo", Some("Ctrl+Z"), Some("undo")),
    Row::Runs("edit.redo", "Redo", Some("Ctrl+Y"), Some("redo")),
    Row::Red("Undo Last Global Action", None, Some("undo")),
    Row::Red("Redo Last Global Action", None, Some("redo")),
    Row::Line,
    Row::Runs("edit.cut", "Cut", Some("Ctrl+X"), Some("cut")),
    Row::Runs("edit.copy", "Copy", Some("Ctrl+C"), Some("copy")),
    Row::Runs("edit.paste", "Paste", Some("Ctrl+V"), Some("paste")),
    Row::Red("Show Clipboard History", Some("Ctrl+Shift+V"), Some("paste")),
    Row::Runs("edit.duplicate", "Duplicate", Some("Ctrl+E, V"), Some("copy")),
    Row::Runs("edit.delete", "Delete", Some("Del"), Some("remove")),
    Row::Line,
    Row::Runs("edit.select-all", "Select All", Some("Ctrl+A"), Some("select-all")),
    Row::Line,
    Row::Red("Insert File As Text...", None, None),
    Row::Submenu("Advanced", true),
    Row::Submenu("Bookmarks", false),
    Row::Submenu("Outlining", true),
    Row::Submenu("Completion List", true),
    Row::Submenu("Multiple Carets", true),
    Row::Submenu("Refactor", false),
    Row::Submenu("Repeated Edit Suggestions", false),
    Row::Line,
    Row::Red("Next Method", None, None),
    Row::Red("Previous Method", None, None),
];

/// A submenu: its label, and the label of each of its rows with the row's command when it works.
type Submenu = (&'static str, &'static [(&'static str, Option<&'static str>)]);

/// The rows of the submenus that have some (MENUBAR-031): each row's label, and its command when it works.
const SUBMENU_ROWS: [Submenu; 4] = [
    (
        "Advanced",
        &[
            ("Format Document", None),
            ("Format Selection", None),
            ("Tabify Selected Lines", None),
            ("Untabify Selected Lines", None),
            ("Make Uppercase", Some("edit.make-uppercase")),
            ("Make Lowercase", Some("edit.make-lowercase")),
            ("Move Selected Lines Up", Some("edit.move-selected-lines-up")),
            ("Move Selected Lines Down", Some("edit.move-selected-lines-down")),
            ("Delete Horizontal White Space", Some("edit.delete-horizontal-white-space")),
            ("View White Space", None),
            ("Word Wrap", None),
            ("Comment Selection", Some("edit.comment-selection")),
            ("Uncomment Selection", Some("edit.uncomment-selection")),
            ("Increase Line Indent", None),
            ("Decrease Line Indent", None),
        ],
    ),
    (
        "Outlining",
        &[
            ("Hide Selection", None),
            ("Toggle Outlining Expansion", Some("edit.toggle-outlining-expansion")),
            ("Toggle All Outlining", Some("edit.toggle-all-outlining")),
            ("Stop Outlining", Some("edit.stop-outlining")),
            ("Stop Hiding Current", None),
            ("Collapse to Definitions", None),
            ("Start Automatic Outlining", Some("edit.start-automatic-outlining")),
        ],
    ),
    (
        "Completion List",
        &[
            ("List Members", Some("edit.list-members")),
            ("Parameter Info", None),
            ("Quick Info", None),
            ("Complete Word", Some("edit.complete-word")),
            ("Toggle Completion Mode", Some("edit.toggle-completion-mode")),
        ],
    ),
    (
        "Multiple Carets",
        &[
            ("Insert Next Matching Caret", Some("edit.insert-next-matching-caret")),
            ("Skip Next Matching Caret", Some("edit.skip-next-matching-caret")),
            ("Insert Carets at All Matching", Some("edit.insert-carets-at-all-matching")),
        ],
    ),
];

/// The commands that act on what has the focus (MENUBAR-030), in the order the cases below list whether they are enabled.
const FOCUSED_COMMANDS: [&str; 6] = ["edit.cut", "edit.copy", "edit.paste", "edit.duplicate", "edit.delete", "edit.select-all"];

/// Returns the text in the field `name` of `row`, or an empty one when it has none.
fn text<'row>(row: &'row Value, name: &str) -> &'row str {
    row.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// Returns the icon of the command that `row` runs.
fn icon_of(shell: &EditShell, row: &Value) -> Option<&'static str> {
    let commands = shell.context.read(CommandDispatcher::commands);
    commands.into_iter().find(|command| command.id.as_str() == text(row, "command")).and_then(|command| command.icon)
}

/// Returns every row of `rows` that runs a command, at any depth.
fn command_rows(rows: &[Value]) -> Vec<Value> {
    rows.iter()
        .flat_map(|row| match row.get("rows").and_then(Value::as_array) {
            Some(inside) => command_rows(inside),
            None if text(row, "kind") == "command" => vec![row.clone()],
            None => Vec::new(),
        })
        .collect()
}

/// Returns whether the row that runs `command` is enabled, or `None` when there is no such row or the command itself does not agree.
fn is_enabled(shell: &EditShell, command: &'static str) -> Option<bool> {
    let rows = command_rows(&shell.edit_menu());
    let row = rows.iter().find(|row| text(row, "command") == command)?.get("isEnabled")?.as_bool()?;
    (row == shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(command)))).then_some(row)
}

/// Covers MENUBAR-028, MENUBAR-029, MENUBAR-032, UNDOREDO-071, THEMEDARK-144, NOTDONE-001 and NOTDONE-002.
#[test]
fn menus_state_when_read_should_list_every_row_of_the_edit_menu_in_order() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");

    // Act
    let rows = shell.edit_menu();

    // Assert
    assert_eq!(rows.len(), EDIT_ROWS.len(), "{rows:#?}");
    for (index, (row, expected)) in rows.iter().zip(&EDIT_ROWS).enumerate() {
        let shown = (text(row, "label"), row.get("shortcut").and_then(Value::as_str), icon_of(&shell, row), row.get("isImplemented"));
        let case = format!("row {index}: {row}");
        match *expected {
            Row::Runs(command, label, shortcut, icon) => {
                assert_eq!((text(row, "command"), shown), (command, (label, shortcut, icon, Some(&json!(true)))), "{case}");
            }
            Row::Red(label, shortcut, icon) => assert_eq!((text(row, "kind"), shown), ("command", (label, shortcut, icon, Some(&json!(false)))), "{case}"),
            Row::Submenu(label, is_implemented) => {
                assert_eq!((text(row, "kind"), shown), ("submenu", (label, None, None, Some(&json!(is_implemented)))), "{case}");
            }
            Row::Line => assert_eq!(text(row, "kind"), "separator", "{case}"),
        }
    }
}

/// Covers MENUBAR-029, MENUBAR-031 and NOTDONE-001: each submenu lists its rows in order, the ones that do nothing yet in red; the other submenus are empty.
#[test]
fn menus_state_when_read_should_list_the_rows_of_the_edit_menus_submenus() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");

    // Act
    let rows = shell.edit_menu();

    // Assert
    let submenus: Vec<&Value> = rows.iter().filter(|row| text(row, "kind") == "submenu").collect();
    assert_eq!(submenus.len(), 9, "{rows:#?}");
    for submenu in submenus {
        let label = text(submenu, "label");
        let expected = SUBMENU_ROWS.iter().find(|(name, _)| *name == label).map_or_else(|| [].as_slice(), |(_, expected)| *expected);
        let inside = submenu.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        let commands: Vec<&Value> = inside.iter().filter(|row| text(row, "kind") == "command").collect();
        let labels: Vec<&str> = commands.iter().map(|row| text(row, "label")).collect();
        assert_eq!(labels, expected.iter().map(|(name, _)| *name).collect::<Vec<_>>(), "submenu: {label}");
        for (row, (_, command)) in commands.into_iter().zip(expected) {
            assert_eq!(row.get("isImplemented"), Some(&json!(command.is_some())), "submenu: {label}: {row}");
            if let Some(command) = command {
                let registered = shell.context.read(CommandDispatcher::commands).into_iter().find(|registered| registered.id.as_str() == *command);
                let shortcut = registered.and_then(|registered| registered.shortcut);
                assert_eq!((text(row, "command"), row.get("shortcut").and_then(Value::as_str)), (*command, shortcut), "submenu: {label}");
            }
        }
    }
}

/// Covers MENUBAR-029: Duplicate works with the shortcut its row shows and with Ctrl+D.
#[test]
fn simulate_keystrokes_when_either_shortcut_of_duplicate_is_pressed_should_duplicate() {
    for keys in ["ctrl-e v", "ctrl-d"] {
        // Arrange
        let mut shell = EditShell::new().expect("the workbench opens");
        shell.open("notes.txt", "one\ntwo\n").expect("the file opens");

        // Act
        shell.press(keys);

        // Assert
        assert_eq!(shell.text(), "one\none\ntwo\n", "case: {keys}");
    }
}

/// Covers MENUBAR-030: the rows that act on what has the focus, and those that act on the active document.
#[test]
fn is_enabled_when_the_focus_is_in_different_places_should_follow_what_the_rows_act_on() {
    let all = [true; 6];
    let none = [false; 6];
    // Whether a document is open, where the focus is, the text typed there, whether it is then selected, whether the clipboard holds text, whether each of
    // the commands that act on what has the focus is enabled, and whether the commands of the text editor are.
    let cases = [
        (false, Place::Nowhere, "", false, true, none, false),
        (false, Place::Tree, "", false, true, none, false),
        (true, Place::Document, "", false, true, all, true),
        (true, Place::Document, "", false, false, [true, true, false, true, true, true], true),
        (true, Place::Nowhere, "", false, true, all, true),
        (true, Place::Tree, "", false, true, none, true),
        (true, Place::SearchBox, "abc", false, true, [false, false, true, false, true, true], true),
        (true, Place::SearchBox, "abc", true, true, [true, true, true, false, true, true], true),
        (true, Place::SearchBox, "abc", true, false, [true, true, false, false, true, true], true),
        (false, Place::SearchBox, "abc", true, true, [true, true, true, false, true, true], false),
    ];

    for (has_document, place, typed, is_selected, has_clipboard_text, expected, is_editor_enabled) in cases {
        // Arrange
        let mut shell = EditShell::new().expect("the workbench opens");
        if has_document {
            shell.open("Sample.cs", "class Sample\n{\n}\n").expect("the file opens");
            shell.focus(Place::Document);
        }
        if has_clipboard_text {
            shell.copy_to_clipboard("copied");
        }

        // Act
        shell.focus(place);
        shell.window.simulate_input(typed);
        if is_selected {
            shell.press("shift-home");
        } else if !typed.is_empty() {
            shell.press("left");
        }

        // Assert
        let case = format!("document: {has_document}, focus: {place:?}, selected: {is_selected}, clipboard: {has_clipboard_text}");
        assert_eq!(FOCUSED_COMMANDS.map(|command| is_enabled(&shell, command)), expected.map(Some), "case: {case}");
        for (label, rows) in SUBMENU_ROWS {
            for command in rows.iter().filter_map(|(_, command)| *command) {
                assert_eq!(is_enabled(&shell, command), Some(is_editor_enabled), "case: {case}: {label}: {command}");
            }
        }
    }
}

/// Covers MENUBAR-030: without a window the commands act on the active document.
#[test]
fn run_when_there_is_no_focus_should_act_on_the_active_document() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    shell.open("notes.txt", "one two").expect("the file opens");
    shell.focus(Place::Nowhere);

    // Act
    let outcomes = ["edit.select-all", "edit.cut", "edit.paste", "edit.paste"].map(|id| shell.run(id, &[]));

    // Assert
    assert_eq!(outcomes, [const { CommandOutcome::Completed }; 4]);
    assert_eq!((shell.text(), shell.clipboard()), ("one twoone two".to_owned(), Some("one two".to_owned())));
}

/// Covers MENUBAR-030: in a text field, Select All, Copy, Cut, Paste and Delete act on its text, from the menu and from a command.
#[test]
fn run_when_a_text_field_has_the_focus_should_edit_its_text_and_leave_the_document_alone() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    shell.open("notes.txt", "one two").expect("the file opens");
    shell.focus(Place::SearchBox);
    shell.window.simulate_input("ab");
    let mut seen = Vec::new();

    // Act
    for id in ["edit.select-all", "edit.copy", "edit.cut", "edit.paste", "edit.paste", "edit.select-all", "edit.delete"] {
        let outcome = shell.run(id, &[]);
        seen.push((id, outcome, shell.search_text()));
    }

    // Assert
    let texts = ["ab", "ab", "", "ab", "abab", "abab", ""];
    for ((id, outcome, search_text), expected) in seen.into_iter().zip(texts) {
        assert_eq!((outcome, search_text.as_str()), (CommandOutcome::Completed, expected), "case: {id}");
    }
    assert_eq!((shell.text().as_str(), shell.clipboard().as_deref()), ("one two", Some("ab")));
}

/// Covers MENUBAR-030: in the tree the rows do nothing rather than change the document, but a command that names the document runs on it.
#[test]
fn run_when_the_tree_has_the_focus_should_change_the_document_only_when_it_is_named() {
    for place in [Place::Tree, Place::SearchBox] {
        // Arrange
        let mut shell = EditShell::new().expect("the workbench opens");
        let path = shell.open("notes.txt", "one\n").expect("the file opens");
        shell.copy_to_clipboard("new ");
        shell.focus(place);

        // Act
        let unnamed = if place == Place::Tree { FOCUSED_COMMANDS.to_vec() } else { vec!["edit.duplicate"] };
        let refused: Vec<CommandOutcome> = unnamed.into_iter().map(|id| shell.run(id, &[])).collect();
        let untouched = shell.text();
        let pasted = shell.run("edit.paste", &[("path", &path)]);
        let duplicated = shell.run("edit.duplicate", &[("path", &path)]);

        // Assert
        assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "case: {place:?}: {refused:?}");
        assert_eq!(untouched, "one\n", "case: {place:?}");
        assert_eq!((pasted, duplicated), (CommandOutcome::Completed, CommandOutcome::Completed), "case: {place:?}");
        assert_eq!((shell.text().as_str(), shell.search_text().as_str()), ("new one\nnew one\n", ""), "case: {place:?}");
    }
}

/// Covers MENUBAR-030: the open menu goes by where the focus was before, and choosing a row acts there.
#[test]
fn simulate_click_when_the_edit_menu_is_open_should_go_by_where_the_focus_was() {
    let cases = [(Place::Document, Some(true)), (Place::SearchBox, Some(true)), (Place::Tree, Some(false))];

    for (place, expected) in cases {
        // Arrange
        let mut shell = EditShell::new().expect("the workbench opens");
        shell.open("notes.txt", "one").expect("the file opens");
        shell.copy_to_clipboard("x");
        shell.focus(place);

        // Act
        let was_drawn = shell.click("menu-strip-Edit");
        let while_open = is_enabled(&shell, "edit.paste");
        let was_row_drawn = shell.click("menu-0-row-11");

        // Assert
        assert!(was_drawn && was_row_drawn, "case: {place:?}");
        assert_eq!(while_open, expected, "case: {place:?}");
        let texts = match place {
            Place::Document => ("xone", ""),
            Place::SearchBox => ("one", "x"),
            Place::Tree | Place::Nowhere => ("one", ""),
        };
        assert_eq!((shell.text().as_str(), shell.search_text().as_str()), texts, "case: {place:?}");
    }
}
