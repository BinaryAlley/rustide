//! Integration tests for the Edit menu: its rows, when they are enabled and what they act on (MENUBAR-028 to MENUBAR-032).

use std::collections::BTreeSet;

use rustide_commands::{Command, CommandId, CommandOutcome, shortcut_keystrokes};
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::edit_shell::{EditShell, Place};

/// What a row of a menu is expected to show.
#[derive(Debug, PartialEq, Eq)]
enum Row {
    /// A row that runs the command with this identifier: its label, shortcut and icon.
    Runs(&'static str, &'static str, Option<&'static str>, Option<&'static str>),
    /// A red row that runs the command with this identifier, which does nothing yet: its label, shortcut and icon.
    Red(&'static str, &'static str, Option<&'static str>, Option<&'static str>),
    /// A submenu: its label, and whether something in it works.
    Submenu(&'static str, bool),
    /// A separator line.
    Line,
}

/// The rows of the Edit menu (MENUBAR-028).
const EDIT_ROWS: [Row; 29] = [
    Row::Submenu("Go To", true),
    Row::Submenu("Find and Replace", true),
    Row::Runs("edit.go-to-base", "Go To Base", Some("Alt+Home"), None),
    Row::Line,
    Row::Runs("edit.undo", "Undo", Some("Ctrl+Z"), Some("undo")),
    Row::Runs("edit.redo", "Redo", Some("Ctrl+Y"), Some("redo")),
    Row::Runs("edit.undo-last-global-action", "Undo Last Global Action", None, Some("undo")),
    Row::Runs("edit.redo-last-global-action", "Redo Last Global Action", None, Some("redo")),
    Row::Line,
    Row::Runs("edit.cut", "Cut", Some("Ctrl+X"), Some("cut")),
    Row::Runs("edit.copy", "Copy", Some("Ctrl+C"), Some("copy")),
    Row::Runs("edit.paste", "Paste", Some("Ctrl+V"), Some("paste")),
    Row::Runs("edit.show-clipboard-history", "Show Clipboard History", Some("Ctrl+Shift+V"), Some("paste")),
    Row::Runs("edit.duplicate", "Duplicate", Some("Ctrl+E, V"), Some("copy")),
    Row::Runs("edit.delete", "Delete", Some("Del"), Some("remove")),
    Row::Line,
    Row::Runs("edit.select-all", "Select All", Some("Ctrl+A"), Some("select-all")),
    Row::Line,
    Row::Runs("edit.insert-file-as-text", "Insert File As Text...", None, None),
    Row::Submenu("Advanced", true),
    Row::Submenu("Bookmarks", true),
    Row::Submenu("Outlining", true),
    Row::Submenu("Completion List", true),
    Row::Submenu("Multiple Carets", true),
    Row::Submenu("Refactor", true),
    Row::Submenu("Repeated Edit Suggestions", false),
    Row::Line,
    Row::Runs("edit.next-method", "Next Method", None, None),
    Row::Runs("edit.previous-method", "Previous Method", None, None),
];

/// The rows of the submenus (MENUBAR-031), except Repeated Edit Suggestions, which has none. Their icons are not specified and not compared.
///
/// A red row shows the product's shortcut, unless Rustide uses those keys for something else, since a shortcut a menu shows also runs its row: Ctrl+Shift+T
/// (Go To File) is Word Transpose (EDITOR-111), and Ctrl+Alt+Left and Right Arrow (the subword rows) stay free (EDITOR-115).
const SUBMENU_ROWS: [(&str, &[Row]); 8] = [
    (
        "Go To",
        &[
            Row::Runs("edit.go-to-line", "Go To Line...", Some("Ctrl+G"), None),
            Row::Runs("edit.go-to-text", "Go To Text...", Some("Shift+Alt+F"), None),
            Row::Runs("edit.go-to-all", "Go To All...", Some("Ctrl+T"), None),
            Row::Runs("edit.go-to-file", "Go To File...", None, None),
            Row::Runs("edit.go-to-recent-file", "Go To Recent File...", Some("Ctrl+1, Ctrl+R"), None),
            Row::Runs("edit.go-to-type", "Go To Type...", Some("Ctrl+1, Ctrl+T"), None),
            Row::Runs("edit.go-to-member", "Go To Member...", Some("Alt+\\"), None),
            Row::Runs("edit.go-to-symbol", "Go To Symbol...", Some("Ctrl+1, Ctrl+S"), None),
            Row::Line,
            Row::Runs("edit.next-issue", "Go To Next Issue in File", Some("Alt+PgDn"), None),
            Row::Runs("edit.previous-issue", "Go To Previous Issue in File", Some("Alt+PgUp"), None),
            Row::Runs("edit.go-to-last-edit-location", "Go To Last Edit Location", Some("Ctrl+Shift+Bkspce"), None),
        ],
    ),
    (
        "Find and Replace",
        &[
            Row::Runs("edit.quick-find", "Quick Find", Some("Ctrl+F"), None),
            Row::Runs("edit.quick-replace", "Quick Replace", Some("Ctrl+H"), None),
            Row::Runs("edit.find-in-files", "Find in Files", Some("Ctrl+Shift+F"), None),
            Row::Runs("edit.replace-in-files", "Replace in Files", Some("Ctrl+Shift+H"), None),
        ],
    ),
    (
        "Advanced",
        &[
            Row::Runs("edit.format-document", "Format Document", Some("Ctrl+E, D"), None),
            Row::Runs("edit.format-selection", "Format Selection", Some("Ctrl+E, F"), None),
            Row::Red("edit.tabify-selected-lines", "Tabify Selected Lines", None, None),
            Row::Red("edit.untabify-selected-lines", "Untabify Selected Lines", None, None),
            Row::Runs("edit.make-uppercase", "Make Uppercase", Some("Ctrl+Shift+U"), None),
            Row::Runs("edit.make-lowercase", "Make Lowercase", Some("Ctrl+U"), None),
            Row::Runs("edit.move-selected-lines-up", "Move Selected Lines Up", Some("Alt+Up Arrow"), None),
            Row::Runs("edit.move-selected-lines-down", "Move Selected Lines Down", Some("Alt+Down Arrow"), None),
            Row::Runs("edit.delete-horizontal-white-space", "Delete Horizontal White Space", Some("Ctrl+K, Ctrl+\\"), None),
            Row::Runs("edit.expand-selection-to-containing-block", "Expand Selection to Containing Block", Some("Shift+Alt+]"), None),
            Row::Runs("edit.expand-selection", "Expand Selection", Some("Shift+Alt+="), None),
            Row::Runs("edit.contract-selection", "Contract Selection", Some("Shift+Alt+-"), None),
            Row::Runs("edit.view-white-space", "View White Space", Some("Ctrl+E, S"), None),
            Row::Red("edit.word-wrap", "Word Wrap", Some("Ctrl+E, W"), None),
            Row::Runs("edit.incremental-search", "Incremental Search", Some("Ctrl+I"), None),
            Row::Runs("edit.toggle-line-comment", "Toggle Line Comment", Some("Ctrl+/"), None),
            Row::Red("edit.toggle-block-comment", "Toggle Block Comment", Some("Ctrl+Shift+/"), None),
            Row::Red("edit.sort-lines", "Sort Lines", Some("Shift+Alt+L, Shift+Alt+S"), None),
            Row::Red("edit.join-lines", "Join Lines", Some("Shift+Alt+L, Shift+Alt+J"), None),
            Row::Red("edit.next-subword", "Next subword", None, None),
            Row::Red("edit.previous-subword", "Previous subword", None, None),
            Row::Red("edit.expand-selection-to-line", "Expand Selection to Line", Some("Shift+Alt+E"), None),
            Row::Runs("edit.comment-selection", "Comment Selection", Some("Ctrl+K, Ctrl+C"), None),
            Row::Runs("edit.uncomment-selection", "Uncomment Selection", Some("Ctrl+K, Ctrl+U"), None),
            Row::Red("edit.increase-line-indent", "Increase Line Indent", None, None),
            Row::Red("edit.decrease-line-indent", "Decrease Line Indent", None, None),
            Row::Submenu("Set End of Line Sequence", false),
            Row::Submenu("Set Indentation", false),
        ],
    ),
    (
        "Bookmarks",
        &[
            Row::Runs("edit.toggle-bookmark", "Toggle Bookmark", Some("Ctrl+B, T"), None),
            Row::Runs("edit.enable-all-bookmarks", "Enable All Bookmarks", None, None),
            Row::Runs("edit.enable-bookmark", "Enable Bookmark", Some("Ctrl+B, E"), None),
            Row::Runs("edit.previous-bookmark", "Previous Bookmark", Some("Ctrl+B, P"), None),
            Row::Runs("edit.next-bookmark", "Next Bookmark", Some("Ctrl+B, N"), None),
            Row::Runs("edit.clear-bookmarks", "Clear Bookmarks", Some("Ctrl+B, C"), None),
            Row::Line,
            Row::Runs("edit.previous-bookmark-in-folder", "Previous Bookmark In Folder", None, None),
            Row::Runs("edit.next-bookmark-in-folder", "Next Bookmark In Folder", None, None),
            Row::Line,
            Row::Runs("edit.previous-bookmark-in-document", "Previous Bookmark In Document", None, None),
            Row::Runs("edit.next-bookmark-in-document", "Next Bookmark In Document", None, None),
            Row::Runs("edit.clear-all-bookmarks-in-document", "Clear All Bookmarks In Document", None, None),
            Row::Line,
            Row::Red("edit.add-task-list-shortcut", "Add Task List Shortcut", Some("Ctrl+K, H"), None),
        ],
    ),
    (
        "Outlining",
        &[
            Row::Runs("edit.toggle-outlining-expansion", "Toggle Outlining Expansion", Some("Ctrl+M, Ctrl+M"), None),
            Row::Runs("edit.toggle-all-outlining", "Toggle All Outlining", Some("Ctrl+M, Ctrl+L"), None),
            Row::Runs("edit.stop-outlining", "Stop Outlining", Some("Ctrl+M, Ctrl+P"), None),
            Row::Red("edit.stop-hiding-current", "Stop Hiding Current", Some("Ctrl+M, Ctrl+U"), None),
            Row::Red("edit.collapse-to-definitions", "Collapse to Definitions", Some("Ctrl+M, Ctrl+O"), None),
        ],
    ),
    (
        "Completion List",
        &[
            Row::Runs("edit.sort-usings", "Sort Usings", None, None),
            Row::Runs("edit.remove-and-sort-usings", "Remove and Sort Usings", Some("Ctrl+R, Ctrl+G"), None),
            Row::Line,
            Row::Runs("edit.list-members", "List Members", Some("Ctrl+J"), None),
            Row::Runs("edit.parameter-info", "Parameter Info", Some("Ctrl+K, P"), None),
            Row::Runs("edit.quick-info", "Quick Info", Some("Ctrl+K, I"), None),
            Row::Runs("edit.complete-word", "Complete Word", Some("Ctrl+Space"), None),
            Row::Runs("edit.toggle-completion-mode", "Toggle Completion Mode", Some("Ctrl+Alt+Space"), None),
            Row::Line,
            Row::Red("edit.surround-with", "Surround With...", Some("Ctrl+K, S"), None),
            Row::Red("edit.insert-snippet", "Insert Snippet...", Some("Ctrl+K, X"), None),
        ],
    ),
    (
        "Multiple Carets",
        &[
            Row::Runs("edit.insert-next-matching-caret", "Insert Next Matching Caret", Some("Shift+Alt+."), None),
            Row::Runs("edit.insert-carets-at-all-matching", "Insert Carets at All Matching", Some("Shift+Alt+;"), None),
            Row::Red("edit.remove-last-caret", "Remove Last Caret", Some("Shift+Alt+,"), None),
            Row::Runs("edit.skip-next-matching-caret", "Skip Next Matching Caret", Some("Ctrl+Shift+Alt+."), None),
            Row::Red("edit.rotate-primary-caret-down", "Rotate Primary Caret Down", None, None),
            Row::Red("edit.rotate-primary-caret-up", "Rotate Primary Caret Up", None, None),
        ],
    ),
    (
        "Refactor",
        &[
            Row::Runs("edit.rename", "Rename...", Some("F2"), Some("rename")),
            Row::Line,
            Row::Red("edit.encapsulate-field", "Encapsulate Field...", Some("Ctrl+R, E"), None),
            Row::Red("edit.extract-interface", "Extract Interface...", Some("Ctrl+R, I"), None),
            Row::Red("edit.remove-parameters", "Remove Parameters...", Some("Ctrl+R, V"), None),
            Row::Red("edit.reorder-parameters", "Reorder Parameters...", Some("Ctrl+R, O"), None),
        ],
    ),
];

/// The submenus with working rows that are left out while no document is active (MENUBAR-030).
const SUBMENUS_OF_A_DOCUMENT: [&str; 4] = ["Outlining", "Completion List", "Multiple Carets", "Refactor"];

/// The first row of Outlining while something is selected (MENUBAR-031).
const HIDE_SELECTION: Row = Row::Red("edit.hide-selection", "Hide Selection", None, None);

/// The row in the place of Stop Outlining while outlining is off (MENUBAR-031).
const START_AUTOMATIC_OUTLINING: Row = Row::Runs("edit.start-automatic-outlining", "Start Automatic Outlining", None, None);

/// The working rows that need more than a text document (MENUBAR-031): what makes each one enabled.
const ROWS_WITH_A_CONDITION: [(&str, &str); 3] = [
    ("edit.skip-next-matching-caret", "edit.insert-next-matching-caret"),
    ("edit.contract-selection", "edit.expand-selection"),
    ("edit.go-to-last-edit-location", "edit.duplicate"),
];

/// The commands that act on what has the focus (MENUBAR-030), in the order the cases below list whether they are enabled.
pub(crate) const FOCUSED_COMMANDS: [&str; 6] = ["edit.cut", "edit.copy", "edit.paste", "edit.duplicate", "edit.delete", "edit.select-all"];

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

/// Returns whether `row` is what `expected` says, apart from its icon.
fn is_as_expected(row: &Value, expected: &Row) -> bool {
    let shown = (text(row, "kind"), text(row, "command"), text(row, "label"), row.get("shortcut").and_then(Value::as_str), row.get("isImplemented"));
    match *expected {
        Row::Runs(command, label, shortcut, _) => shown == ("command", command, label, shortcut, Some(&json!(true))),
        Row::Red(command, label, shortcut, _) => shown == ("command", command, label, shortcut, Some(&json!(false))),
        Row::Submenu(label, is_implemented) => shown == ("submenu", "", label, None, Some(&json!(is_implemented))),
        Row::Line => shown == ("separator", "", "", None, None),
    }
}

/// Returns the rows of the submenu `label` of the Edit menu.
fn submenu_rows(shell: &EditShell, label: &str) -> Vec<Value> {
    let rows = shell.edit_menu();
    rows.iter().find(|row| text(row, "label") == label).and_then(|row| row.get("rows")).and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the labels of `rows`, with an empty one for a separator.
fn labels_of(rows: &[Value]) -> Vec<&str> {
    rows.iter().map(|row| text(row, "label")).collect()
}

/// Returns the keys of every shortcut of `command`, each as its key presses in order, or `None` when one of them cannot be pressed.
fn keys_of(command: &Command) -> Option<Vec<Vec<String>>> {
    let shortcuts = command.shortcut.iter().chain(command.more_shortcuts);
    shortcuts.map(|shortcut| shortcut_keystrokes(shortcut).map(|keys| keys.split(' ').map(str::to_owned).collect())).collect()
}

/// Returns whether the same key press can reach `first` and `second`: the place where the shortcuts of one work is inside that of the other, and
/// it is not the case that one alone belongs to a window and has the first right to its keys there, as Ctrl+E goes to the search box of the Breakpoints window.
fn can_meet(first: &Command, second: &Command) -> bool {
    let belongs_to_a_window = |command: &Command| command.preferred_context.is_some() && command.preferred_context == command.shortcut_context;
    if belongs_to_a_window(first) != belongs_to_a_window(second) {
        return false;
    }
    let [first, second] =
        [first, second].map(|command| -> BTreeSet<&str> { command.shortcut_context.iter().flat_map(|context| context.split(" && ")).collect() });
    first.is_subset(&second) || second.is_subset(&first)
}

/// Returns whether the row that runs `command` is enabled, or `None` when there is no such row or the command itself does not agree.
pub(crate) fn is_enabled(shell: &EditShell, command: &'static str) -> Option<bool> {
    let rows = command_rows(&shell.edit_menu());
    let row = rows.iter().find(|row| text(row, "command") == command)?.get("isEnabled")?.as_bool()?;
    (row == can_run(shell, command)).then_some(row)
}

/// Returns whether `command` itself is enabled, whether or not a row runs it.
fn can_run(shell: &EditShell, command: &'static str) -> bool {
    shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(command)))
}

/// Covers MENUBAR-028, MENUBAR-029, MENUBAR-032, UNDOREDO-071, THEMEDARK-144, NOTDONE-001 and NOTDONE-002. While a document is active no row is left out.
#[test]
fn menus_state_when_read_should_list_every_row_of_the_edit_menu_in_order() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    shell.open("Sample.cs", "class Sample\n{\n}\n").expect("the file opens");

    // Act
    let rows = shell.edit_menu();

    // Assert
    assert_eq!(rows.len(), EDIT_ROWS.len(), "{rows:#?}");
    for (index, (row, expected)) in rows.iter().zip(&EDIT_ROWS).enumerate() {
        assert!(is_as_expected(row, expected), "row {index}: {row} is not {expected:?}");
        if let Row::Runs(_, _, _, icon) | Row::Red(_, _, _, icon) = expected {
            assert_eq!(icon_of(&shell, row), *icon, "row {index}: {row}");
        }
    }
}

/// Covers MENUBAR-029, MENUBAR-031, MENUBAR-032, NOTDONE-001, NOTDONE-002 and NOTDONE-006: each submenu lists its rows in order, the ones that do nothing
/// yet in red.
#[test]
fn menus_state_when_read_should_list_the_rows_of_the_edit_menus_submenus() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    shell.open("Sample.cs", "class Sample\n{\n}\n").expect("the file opens");
    let mut differences = Vec::new();

    // Act
    let menu = shell.edit_menu();

    // Assert
    for submenu in menu.iter().filter(|row| text(row, "kind") == "submenu") {
        let label = text(submenu, "label");
        let expected = SUBMENU_ROWS.iter().find(|(name, _)| *name == label).map_or_else(|| [].as_slice(), |(_, rows)| *rows);
        let rows = submenu_rows(&shell, label);
        let wrong = rows.iter().zip(expected).enumerate().find(|(_, (row, expected_row))| !is_as_expected(row, expected_row));
        if let Some((index, (row, expected_row))) = wrong {
            differences.push(format!("{label}, row {index}: {row} is not {expected_row:?}"));
        } else if rows.len() != expected.len() {
            differences.push(format!("{label} has {} rows, not {}: {:?}", rows.len(), expected.len(), labels_of(&rows)));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// Covers MENUBAR-031: Hide Selection is there with a selection only, and Start Automatic Outlining stands in the place of Stop Outlining while outlining is
/// off, in the state and in the open menu.
#[test]
fn menus_state_when_the_document_changes_should_list_the_rows_of_outlining_that_apply() {
    let usual: Vec<&Row> = SUBMENU_ROWS.iter().filter(|(label, _)| *label == "Outlining").flat_map(|(_, rows)| *rows).collect();
    let with_selection: Vec<&Row> = [&HIDE_SELECTION].into_iter().chain(usual.iter().copied()).collect();
    let while_off: Vec<&Row> =
        usual.iter().map(|row| if matches!(row, Row::Runs("edit.stop-outlining", ..)) { &START_AUTOMATIC_OUTLINING } else { *row }).collect();
    let cases = [(None, usual), (Some("edit.select-all"), with_selection), (Some("edit.stop-outlining"), while_off)];

    for (command, expected) in cases {
        // Arrange
        let mut shell = EditShell::new().expect("the workbench opens");
        shell.open("Sample.cs", "class Sample\n{\n}\n").expect("the file opens");

        // Act
        let outcome = command.map(|id| shell.run(id, &[]));

        // Assert
        assert!(outcome.is_none_or(|outcome| outcome == CommandOutcome::Completed), "case: {command:?}");
        let rows = submenu_rows(&shell, "Outlining");
        let is_listed = rows.len() == expected.len() && rows.iter().zip(&expected).all(|(row, expected_row)| is_as_expected(row, expected_row));
        assert!(is_listed, "case: {command:?}: {:?} are not {expected:?}", labels_of(&rows));
        assert!(rows.iter().all(|row| row.get("isEnabled") == Some(&json!(true))), "case: {command:?}: {rows:?}");
        let was_drawn = shell.click("menu-strip-Edit") && shell.click("menu-0-row-21");
        let drawn = ["menu-1-row-4", "menu-1-row-5"].map(|selector| shell.window.debug_bounds(selector).is_some());
        assert!(was_drawn, "case: {command:?}");
        assert_eq!(drawn, [true, expected.len() > 5], "case: {command:?}: the open menu has the rows of the state");
    }
}

/// Covers MENUBAR-029 and MENUBAR-031: the keys a red row shows can be pressed, and no other command that can get the same key press uses them.
#[test]
fn create_when_called_should_give_the_red_rows_of_the_edit_menu_keys_of_their_own() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let rows = EDIT_ROWS.iter().chain(SUBMENU_ROWS.iter().flat_map(|(_, rows)| *rows));
    let red: Vec<&str> = rows.filter_map(|row| if let Row::Red(id, ..) = row { Some(*id) } else { None }).collect();

    // Act
    let commands = shell.context.read(CommandDispatcher::commands);

    // Assert
    let mut differences = Vec::new();
    for id in red {
        let Some(command) = commands.iter().find(|command| command.id.as_str() == id) else {
            differences.push(format!("{id} is not registered"));
            continue;
        };
        let Some(keys) = keys_of(command) else {
            differences.push(format!("{id} has a shortcut that cannot be pressed: {:?}", command.shortcut));
            continue;
        };
        for other in commands.iter().filter(|other| other.id != command.id && can_meet(command, other)) {
            let taken = keys_of(other).unwrap_or_default();
            if keys.iter().any(|own| taken.iter().any(|others| own.starts_with(others) || others.starts_with(own))) {
                differences.push(format!("{id} shares the keys {:?} with {}", command.shortcut, other.id));
            }
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// Covers MENUBAR-029: Duplicate works with the shortcut its row shows. Ctrl+D only begins the shortcuts of the debugger.
#[test]
fn simulate_keystrokes_when_the_shortcut_of_duplicate_is_pressed_should_duplicate() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    shell.open("notes.txt", "one\ntwo\n").expect("the file opens");

    // Act
    shell.press("ctrl-e v");

    // Assert
    assert_eq!(shell.text(), "one\none\ntwo\n");
}

/// Covers MENUBAR-030 and MENUBAR-052: the rows that act on what has the focus, and those that act on the active document. A row that is left out without a
/// document has a command that cannot run then.
#[test]
fn is_enabled_when_the_focus_is_in_different_places_should_follow_what_the_rows_act_on() {
    let all = [true; 6];
    // The tree of the Solution Explorer, which is in use when no document is, can select all of its rows (FILEOP-144).
    let in_the_tree = [false, false, false, false, false, true];
    // Whether a document is open, where the focus is, the text typed there, whether it is then selected, whether the clipboard holds text, whether each of
    // the commands that act on what has the focus is enabled, and whether the commands of the text editor are.
    let cases = [
        (false, Place::Nowhere, "", false, true, in_the_tree, false),
        (false, Place::Tree, "", false, true, in_the_tree, false),
        (true, Place::Document, "", false, true, all, true),
        (true, Place::Document, "", false, false, [true, true, false, true, true, true], true),
        (true, Place::Nowhere, "", false, true, all, true),
        (true, Place::Tree, "", false, true, in_the_tree, true),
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
        for (command, is_expected) in FOCUSED_COMMANDS.into_iter().zip(expected) {
            let is_listed = has_document || command != "edit.duplicate";
            assert_eq!(is_enabled(&shell, command), is_listed.then_some(is_expected), "case: {case}: {command}");
            assert!(is_listed || !can_run(&shell, command), "case: {case}: {command}");
        }
        for (submenu, row) in SUBMENU_ROWS.iter().flat_map(|(label, rows)| rows.iter().map(move |row| (*label, row))) {
            let Row::Runs(command, ..) = *row else { continue };
            if !has_document && SUBMENUS_OF_A_DOCUMENT.contains(&submenu) {
                assert_eq!((is_enabled(&shell, command), can_run(&shell, command)), (None, false), "case: {case}: {command}");
                continue;
            }
            // Find in Files and Replace in Files open a window and need neither a document nor the focus (FINDFILES-001). Without a document Quick Find and
            // Quick Replace open the same window (QUICKFIND-001). The box of Go To All needs neither, too (GOTOALL-001).
            let opens_the_window = matches!(command, "edit.find-in-files" | "edit.replace-in-files" | "edit.quick-find" | "edit.quick-replace")
                || matches!(command, "edit.go-to-all" | "edit.go-to-file" | "edit.go-to-type" | "edit.go-to-member" | "edit.go-to-text")
                || matches!(command, "edit.go-to-recent-file" | "edit.go-to-symbol");
            // There is no bookmark yet, so only the first one can be set (BOOKMARK-004, BOOKMARK-023, BOOKMARK-030).
            let needs_a_bookmark = submenu == "Bookmarks" && command != "edit.toggle-bookmark";
            // The file is in no loaded project (USINGS-002).
            let needs_a_project = matches!(command, "edit.sort-usings" | "edit.remove-and-sort-usings");
            let has_condition = needs_a_bookmark || needs_a_project || ROWS_WITH_A_CONDITION.iter().any(|(conditional, _)| *conditional == command);
            let is_expected = opens_the_window || is_editor_enabled && !has_condition;
            assert_eq!(is_enabled(&shell, command), Some(is_expected), "case: {case}: {command}");
        }
    }
}

/// Covers MENUBAR-031 and NAVHIST-044: Skip Next Matching Caret needs a second caret, Contract Selection something that was expanded, and Go To Last Edit
/// Location an edit.
#[test]
fn is_enabled_when_a_row_needs_more_than_a_document_should_follow_the_carets_and_the_selection() {
    for (command, condition) in ROWS_WITH_A_CONDITION {
        // Arrange
        let shell = EditShell::new().expect("the workbench opens");
        shell.open("Sample.cs", "class Sample\n{\n    Sample Next;\n}\n").expect("the file opens");
        shell.run("editor.set-selection", &[("anchor", "6"), ("head", "12")]);
        let before = is_enabled(&shell, command);

        // Act
        let outcome = shell.run(condition, &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {command}");
        assert_eq!((before, is_enabled(&shell, command)), (Some(false), Some(true)), "case: {command}");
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

/// Covers MENUBAR-030: a command that shows a tool window whose box has the focus already leaves the focus there, so the rows go on acting on the box, also
/// while the user works in another program. A box that keeps the focus of the main window is left alone while such a command shows a floating window.
#[test]
fn run_when_a_tool_window_is_shown_again_should_act_on_the_field_that_has_the_focus() {
    for (is_active, is_floating) in [(true, false), (false, false), (false, true)] {
        // Arrange
        let mut shell = EditShell::new().expect("the workbench opens");
        shell.open("notes.txt", "one two").expect("the file opens");
        if is_floating {
            shell.run("window.float", &[("toolWindow", "output")]);
            shell.settle();
        }
        shell.window.update(|opened, _| opened.activate_window());
        shell.dock_find_in_files();
        shell.run("edit.find-in-files", &[]);
        shell.settle();
        shell.press("ctrl-a");
        shell.window.simulate_input("ab");
        if !is_active {
            shell.window.deactivate_window();
        }

        // Act
        let shown = shell.run(if is_floating { "view.output" } else { "edit.find-in-files" }, &[]);
        shell.settle();
        let deleted = shell.run("edit.delete", &[]);

        // Assert
        // The command that shows the window selects the text in its box, so Delete takes all of it.
        let case = format!("active: {is_active}, floating: {is_floating}");
        assert_eq!(shown, CommandOutcome::Completed, "case: {case}");
        assert_eq!(deleted == CommandOutcome::Completed, !is_floating, "case: {case}: {deleted:?}");
        assert_eq!(shell.state("find-in-files.window")["text"], if is_floating { "ab" } else { "" }, "case: {case}");
        assert_eq!(shell.text(), "one two", "case: {case}");
    }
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
        let unnamed = if place == Place::Tree { FOCUSED_COMMANDS.into_iter().filter(|id| *id != "edit.select-all").collect() } else { vec!["edit.duplicate"] };
        let refused: Vec<CommandOutcome> = unnamed.into_iter().map(|id| shell.run(id, &[])).collect();
        // The tree selects its own rows, and nothing in the document (FILEOP-144).
        let selected = (place == Place::Tree).then(|| shell.run("edit.select-all", &[]));
        let untouched = shell.text();
        let pasted = shell.run("edit.paste", &[("path", &path)]);
        let duplicated = shell.run("edit.duplicate", &[("path", &path)]);

        // Assert
        assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "case: {place:?}: {refused:?}");
        assert!(selected.is_none_or(|outcome| outcome == CommandOutcome::Completed), "case: {place:?}");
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
