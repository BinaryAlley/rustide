//! Integration tests for the text editor's context menu (specs/editor/editor-context-menu.md): its rows, the rows that are
//! not implemented yet, its icons, and opening it with the mouse.

use std::{cell::Cell, ops::Range, rc::Rc, slice};

use gpui::{App, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, point, px};
use rustide_commands::{Command, CommandArguments, CommandAvailability, CommandId, CommandOutcome, MenuItem};
use rustide_editor_view::{EDITOR_BREAKPOINT_ROWS, EDITOR_GIT_ROWS, EDITOR_WATCH_ROWS};
use rustide_user_interface::{CommandDispatcher, CommandHandler, register_menu_group_rows};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{LOWER, SurfaceShell, line_range, lower_fill, numbered_lines, surface_of},
};

/// One row of the menu as the capture shows it, without the Copilot row and its separator (EDCTX-001, EDCTX-002).
#[derive(Debug)]
enum ExpectedRow {
    /// A row that runs a command: its identifier, label, shortcut and whether it works.
    Command(&'static str, &'static str, Option<&'static str>, bool),
    /// A submenu row: its label and whether something in it works.
    Submenu(&'static str, bool),
    /// A separator line.
    Line,
}

/// The rows of the context menu in order (EDCTX-001 to EDCTX-006).
const EXPECTED_ROWS: [ExpectedRow; 35] = [
    ExpectedRow::Command("edit.quick-actions", "Quick Actions and Refactorings...", Some("Ctrl+."), true),
    ExpectedRow::Command("edit.rename", "Rename...", Some("F2"), true),
    ExpectedRow::Command("edit.remove-and-sort-usings", "Remove and Sort Usings", Some("Ctrl+R, Ctrl+G"), false),
    ExpectedRow::Line,
    ExpectedRow::Command("edit.peek-definition", "Peek Definition", Some("Alt+F12"), true),
    ExpectedRow::Command("edit.go-to-definition", "Go To Definition", Some("F12"), true),
    ExpectedRow::Command("edit.go-to-base", "Go To Base", Some("Alt+Home"), true),
    ExpectedRow::Command("edit.go-to-implementation", "Go To Implementation", Some("Ctrl+F12"), true),
    ExpectedRow::Command("edit.find-all-references", "Find All References", Some("Ctrl+K, R"), true),
    ExpectedRow::Command("edit.view-call-hierarchy", "View Call Hierarchy", Some("Ctrl+K, Ctrl+T"), false),
    ExpectedRow::Command("edit.track-value-source", "Track Value Source", None, false),
    ExpectedRow::Line,
    ExpectedRow::Command("editor.run-tests", "Run Tests", Some("Ctrl+R, T"), false),
    ExpectedRow::Command("editor.debug-tests", "Debug Tests", Some("Ctrl+R, Ctrl+T"), false),
    ExpectedRow::Command("editor.show-in-test-explorer", "Show in Test Explorer", None, false),
    ExpectedRow::Command("editor.create-unit-tests", "Create Unit Tests", None, false),
    ExpectedRow::Line,
    ExpectedRow::Submenu("Breakpoint", false),
    ExpectedRow::Line,
    ExpectedRow::Command("editor.run-to-cursor", "Run To Cursor", Some("Ctrl+F10"), false),
    ExpectedRow::Command("editor.force-run-to-cursor", "Force Run To Cursor", None, false),
    ExpectedRow::Line,
    ExpectedRow::Command("editor.execute-in-interactive", "Execute in Interactive", Some("Ctrl+E, Ctrl+E"), false),
    ExpectedRow::Line,
    ExpectedRow::Submenu("Snippet", false),
    ExpectedRow::Line,
    ExpectedRow::Command("edit.cut", "Cut", Some("Ctrl+X"), true),
    ExpectedRow::Command("edit.copy", "Copy", Some("Ctrl+C"), true),
    ExpectedRow::Command("edit.paste", "Paste", Some("Ctrl+V"), true),
    ExpectedRow::Line,
    ExpectedRow::Submenu("Annotation", false),
    ExpectedRow::Line,
    ExpectedRow::Submenu("Outlining", true),
    ExpectedRow::Line,
    ExpectedRow::Submenu("Git", false),
];

/// Returns the text of the field `name` of `row`, or an empty one.
fn text<'row>(row: &'row Value, name: &str) -> &'row str {
    row.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// Returns the rows of the context menu as the state of the active document lists them.
fn rows(fixture: &EditorFixture) -> Vec<Value> {
    fixture.state().get("contextMenu").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns whether `row` is what `expected` says.
fn is_as_expected(row: &Value, expected: &ExpectedRow) -> bool {
    match *expected {
        ExpectedRow::Command(command, label, shortcut, is_implemented) => {
            (
                text(row, "kind"),
                text(row, "command"),
                text(row, "label"),
                row.get("shortcut").and_then(Value::as_str),
                row.get("isImplemented").and_then(Value::as_bool),
            ) == ("command", command, label, shortcut, Some(is_implemented))
        }
        ExpectedRow::Submenu(label, is_implemented) => {
            (text(row, "kind"), text(row, "label"), row.get("isImplemented").and_then(Value::as_bool)) == ("submenu", label, Some(is_implemented))
        }
        ExpectedRow::Line => text(row, "kind") == "separator",
    }
}

/// Returns the row of the menu with the label `label`.
fn row_with_label(fixture: &EditorFixture, label: &str) -> Value {
    rows(fixture).into_iter().find(|row| text(row, "label") == label).unwrap_or(Value::Null)
}

/// Returns where the character range `range` of the active document is in the window, in logical pixels.
#[expect(clippy::expect_used, reason = "text that is not in view must fail the test that needs its place")]
fn place_of(shell: &mut SurfaceShell, range: Range<usize>) -> Point<Pixels> {
    shell.mark(&LOWER, slice::from_ref(&range));
    let painted = shell.painted(lower_fill).first().map(|quad| quad.bounds).expect("the text is in view");
    shell.update(|surface, app| surface.set_marks(&LOWER, None, app));
    let scale = shell.window.update(|window, _| window.scale_factor());
    let center = painted.center();
    point(px(center.x.as_f32() / scale), px(center.y.as_f32() / scale))
}

/// Presses the right mouse button at `position`.
pub(crate) fn right_click(shell: &mut SurfaceShell, position: Point<Pixels>) {
    let modifiers = Modifiers::none();
    shell.window.simulate_event(MouseDownEvent { button: MouseButton::Right, position, modifiers, click_count: 1, first_mouse: false });
    shell.window.simulate_event(MouseUpEvent { button: MouseButton::Right, position, modifiers, click_count: 1 });
    shell.draw();
}

/// Covers EDCTX-001, EDCTX-002, EDCTX-005 and EDCTX-006: the state lists every row as captured, without the Copilot row.
#[test]
fn context_menu_state_when_read_should_list_the_rows_of_the_capture_without_copilot() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Use.cs", "class Use { }\n").expect("the file opens");

    // Act
    let state = fixture.state();
    let shown = rows(&fixture);

    // Assert
    assert_eq!(state.get("isContextMenuOpen"), Some(&json!(false)));
    assert_eq!(shown.len(), EXPECTED_ROWS.len(), "{shown:#?}");
    for (index, (row, expected)) in shown.iter().zip(&EXPECTED_ROWS).enumerate() {
        assert!(is_as_expected(row, expected), "row {index}: {row} is not {expected:?}");
    }
    let serialized = serde_json::to_string(&state).expect("the state always serializes").to_lowercase();
    assert!(!serialized.contains("copilot"), "no Copilot row, icon or command is in the state");
    let commands = fixture.context.read(CommandDispatcher::commands);
    assert!(
        commands.iter().all(|command| !command.id.as_str().to_lowercase().contains("copilot") && !command.label.to_lowercase().contains("copilot")),
        "no Copilot command is registered"
    );
}

/// Covers EDCTX-003, EDCTX-004 and EDCTX-006: commands, icons and submenus follow the command registry.
#[test]
fn context_menu_when_open_should_mark_what_is_not_implemented_and_share_the_outlining_rows() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Use.cs", "class Use { }\n").expect("the file opens");
    let commands = fixture.context.read(CommandDispatcher::commands);
    let find_command = |id: &str| commands.iter().find(|command| command.id.as_str() == id).cloned();

    // Act
    let expected_icons = [
        ("edit.quick-actions", Some("quick-actions")),
        ("edit.rename", Some("rename")),
        ("edit.peek-definition", Some("peek-definition")),
        ("edit.go-to-definition", Some("go-to-definition")),
        ("edit.view-call-hierarchy", Some("call-hierarchy")),
        ("editor.run-tests", Some("run-tests")),
        ("editor.debug-tests", Some("debug-tests")),
        ("edit.cut", Some("cut")),
        ("edit.copy", Some("copy")),
        ("edit.paste", Some("paste")),
        ("edit.go-to-base", None),
        ("edit.go-to-implementation", None),
        ("edit.find-all-references", None),
        ("edit.track-value-source", None),
    ];
    let icons: Vec<(&str, Option<&'static str>)> = expected_icons.iter().map(|(id, _)| (*id, find_command(id).and_then(|found| found.icon))).collect();
    let outlining = row_with_label(&fixture, "Outlining");
    let outlining_labels: Vec<&str> = outlining.get("rows").and_then(Value::as_array).into_iter().flatten().map(|row| text(row, "label")).collect();
    let empty_submenus = ["Breakpoint", "Snippet", "Annotation", "Git"].map(|label| {
        let row = row_with_label(&fixture, label);
        (row.get("rows").and_then(Value::as_array).map(Vec::len), row.get("isImplemented").and_then(Value::as_bool))
    });

    // Assert
    assert_eq!(icons, expected_icons);
    for id in ["edit.view-call-hierarchy", "edit.track-value-source", "editor.run-tests"] {
        assert_eq!(find_command(id).map(|found| found.availability), Some(CommandAvailability::NotImplemented), "{id}");
    }
    assert!(outlining_labels.contains(&"Toggle Outlining Expansion") && outlining_labels.contains(&"Collapse to Definitions"), "{outlining_labels:?}");
    assert_eq!(empty_submenus, [(Some(0), Some(false)); 4]);
    let paste = rows(&fixture).into_iter().find(|row| text(row, "command") == "edit.paste").unwrap_or(Value::Null);
    assert_eq!(paste.get("isEnabled").and_then(Value::as_bool), Some(false), "Paste is disabled with nothing on the clipboard");
    let implemented: Vec<&str> = fixture
        .context
        .read(|app| commands.iter().filter(|command| CommandDispatcher::is_implemented(app, command.id)).map(|command| command.id.as_str()).collect());
    assert!(implemented.contains(&"edit.go-to-definition") && implemented.contains(&"edit.go-to-base") && implemented.contains(&"edit.go-to-implementation"));
    assert!(implemented.contains(&"edit.peek-definition"), "PEEK-001: Peek Definition is implemented");
    assert!(implemented.iter().all(|id| !id.contains("copilot")));
}

/// Covers EDCTX-004, TESTEXP-031 and AGENTS.md rule 60: a row that does nothing yet is listed until a feature registers a command with its identifier,
/// which takes its place. The row then works and runs what the feature registered, and the rows beside it stay as they were.
#[test]
fn context_menu_when_a_feature_brings_the_command_of_a_row_should_show_the_row_as_implemented_and_run_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Use.cs", "class Use { }\n").expect("the file opens");
    let id = CommandId::new("editor.run-tests");
    let run_count = Rc::new(Cell::new(0_u32));
    let counted = Rc::clone(&run_count);
    let handler: CommandHandler = Rc::new(move |_, _| {
        counted.set(counted.get().saturating_add(1));
        Ok(())
    });
    let row_of = |command: &str| rows(&fixture).into_iter().find(|row| text(row, "command") == command).unwrap_or(Value::Null);
    let before = row_of("editor.run-tests").get("isImplemented").and_then(Value::as_bool);

    // Act
    let registered = fixture.context.update(|app| CommandDispatcher::register(app, Command::new(id, "Run Tests").with_shortcut("Ctrl+R, T"), Some(handler)));
    let outcome = fixture.context.update(|app| CommandDispatcher::run(id, &CommandArguments::default(), app));

    // Assert
    assert_eq!(before, Some(false));
    assert!(registered.is_ok(), "{registered:?}");
    assert_eq!((outcome, run_count.get()), (CommandOutcome::Completed, 1));
    let run_tests = row_of("editor.run-tests");
    assert_eq!((text(&run_tests, "label"), run_tests.get("isImplemented").and_then(Value::as_bool)), ("Run Tests", Some(true)));
    assert_eq!(row_of("editor.debug-tests").get("isImplemented").and_then(Value::as_bool), Some(false));
}

/// Covers EDCTX-003 and EDCTX-005: a right click opens the menu, moves the caret when it is outside the selection, keeps the selection when it is inside, and
/// Esc closes it.
#[test]
fn pointer_down_when_the_right_button_is_pressed_should_open_the_menu_and_place_the_caret() {
    // Arrange
    let mut shell = SurfaceShell::new("Shop.cs", "class Shelf { void Fill() { Shelf s; } }\n").expect("the document opens");
    let position = place_of(&mut shell, 12..13);

    // Act
    right_click(&mut shell, position);
    let (is_open, caret) = (shell.fixture.state().get("isContextMenuOpen").cloned(), shell.fixture.selection());

    // Assert
    assert_eq!(is_open, Some(json!(true)));
    assert_eq!(caret, (13, 13), "the right click in the middle of the character at byte 12 placed the caret at the nearer boundary");
    shell.window.simulate_keystrokes("escape");
    shell.draw();
    assert_eq!(shell.fixture.state().get("isContextMenuOpen"), Some(&json!(false)), "Esc closes the menu");
}

/// Covers EDCTX-003: a right click inside the selection keeps it.
#[test]
fn pointer_down_when_the_right_button_is_pressed_inside_the_selection_should_keep_it() {
    // Arrange
    let mut shell = SurfaceShell::new("Shop.cs", "class Shelf { }\n").expect("the document opens");
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", "11")]);
    let position = place_of(&mut shell, 2..3);

    // Act
    right_click(&mut shell, position);

    // Assert
    assert_eq!(shell.fixture.selection(), (0, 11));
    assert_eq!(shell.fixture.state().get("isContextMenuOpen"), Some(&json!(true)));
}

/// Covers EDCTX-005: closing the document takes its open menu away.
#[test]
fn close_document_when_the_context_menu_is_open_should_close_it() {
    // Arrange
    let mut shell = SurfaceShell::new("Shop.cs", "class Shelf { }\n").expect("the document opens");
    shell.fixture.open("Other.cs", "class Other { }\n").expect("the other file opens");
    shell.draw();
    shell.surface = surface_of(&shell.fixture).expect("the other document shows its text");
    let path = shell.fixture.active_path().unwrap_or_default();
    let position = place_of(&mut shell, 1..2);
    right_click(&mut shell, position);
    let was_open = shell.fixture.state().get("isContextMenuOpen").cloned();

    // Act
    shell.run("window.close-document", &[("path", &path)]);
    let is_drawn = shell.window.debug_bounds("menu-0").is_some();

    // Assert
    assert_eq!(was_open, Some(json!(true)));
    assert_eq!(shell.fixture.state().get("isContextMenuOpen"), Some(&json!(false)), "the document left has no menu open");
    assert!(!is_drawn, "the menu is gone from the window");
}

/// Covers EDCTX-009 and CTXMENU-010: Shift+F10 and the menu key open the menu below the caret, which is scrolled into view first. The selection stays. With
/// other keys held none opens.
#[test]
fn context_menu_when_opened_with_the_keyboard_should_stand_below_the_caret() {
    for key in ["shift-f10", "menu"] {
        // Arrange
        let text = numbered_lines(400);
        let mut shell = SurfaceShell::new("Shop.cs", &text).expect("the document opens");
        let line = line_range(&text, 1);
        shell.run("editor.set-selection", &[("anchor", &line.start.to_string()), ("head", &(line.start + 3).to_string())]);
        for _ in 0..100 {
            shell.fixture.run("editor.scroll-line-down", &[]);
        }
        shell.draw();
        let (was_in_view, selection) = (shell.is_in_view(1), shell.fixture.selection());
        shell.window.simulate_keystrokes("ctrl-shift-f10 alt-menu");
        shell.draw();
        let with_other_keys = shell.fixture.state().get("isContextMenuOpen").cloned();

        // Act
        shell.window.simulate_keystrokes(key);
        shell.draw();

        // Assert
        let is_open = shell.fixture.state().get("isContextMenuOpen").cloned();
        assert_eq!((was_in_view, with_other_keys, is_open), (false, Some(json!(false)), Some(json!(true))), "case: {key}");
        assert_eq!(shell.fixture.selection(), selection, "case: {key}");
        assert!(shell.is_in_view(1), "case: {key}: the line with the caret is not in view");
        let menu = shell.window.debug_bounds("menu-0").expect("the menu is drawn");
        let before_caret = place_of(&mut shell, line.start + 2..line.start + 3);
        let below = menu.top() - before_caret.y;
        assert!(below > px(4.0) && below < px(20.0), "case: {key}: {menu:?} is not directly below the caret after {before_caret:?}");
        assert!((menu.left() - before_caret.x).abs() < px(12.0), "case: {key}: {menu:?} is not at the caret after {before_caret:?}");
    }
}

/// Covers GITLINK-025 and AGENTS.md rule 57: the Git submenu has the rows that a feature gives it, read each time.
#[test]
fn context_menu_when_a_feature_gives_the_git_rows_should_show_them_in_the_submenu() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Use.cs", "class Use { }\n").expect("the file opens");
    let given = Rc::new(|_: &App| vec![MenuItem::Command(CommandId::new("edit.copy"))]);

    // Act
    let registered = fixture.context.update(|app| register_menu_group_rows(app, EDITOR_GIT_ROWS, given));
    let row = row_with_label(&fixture, "Git");

    // Assert
    assert_eq!(registered, Ok(()));
    assert_eq!(row.pointer("/rows/0/command"), Some(&json!("edit.copy")), "{row}");
    assert_eq!(row.get("isImplemented"), Some(&json!(true)));
}

/// Covers NOTDONE-007, EDCTX-010 and GITLINK-025: the submenus Breakpoint and Git are dimmed while their feature has no rows, and marked as not implemented
/// only without the feature.
#[test]
fn context_menu_when_a_feature_has_no_rows_for_the_text_should_dim_its_submenu() {
    for (label, group) in [("Breakpoint", EDITOR_BREAKPOINT_ROWS), ("Git", EDITOR_GIT_ROWS)] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("Use.cs", "class Use { }\n").expect("the file opens");
        let look = |row: &Value| (row.get("isImplemented").cloned(), row.get("isEnabled").cloned());
        let without_feature = look(&row_with_label(&fixture, label));

        // Act
        fixture.context.update(|app| register_menu_group_rows(app, group, Rc::new(|_| Vec::new()))).expect("the group is new");
        let without_rows = look(&row_with_label(&fixture, label));

        // Assert
        assert_eq!(without_feature, (Some(json!(false)), None), "{label}");
        assert_eq!(without_rows, (Some(json!(true)), Some(json!(false))), "{label}");
    }
}

/// Covers VARIABLES-134: the rows about watches stand between Breakpoint and Run To Cursor with a separator below them, and leave nothing behind when they go.
#[test]
fn context_menu_when_a_feature_gives_rows_about_watches_should_show_them_above_run_to_cursor() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Text.txt", "one").expect("the file can be opened");
    let is_there = Rc::new(Cell::new(false));
    let asked = Rc::clone(&is_there);
    let give = move |_: &App| if asked.get() { vec![MenuItem::Command(CommandId::new("test.watch"))] } else { Vec::new() };
    fixture.context.update(|app| {
        CommandDispatcher::register(app, Command::new(CommandId::new("test.watch"), "Test Watch"), None).expect("the command is new");
        register_menu_group_rows(app, EDITOR_WATCH_ROWS, Rc::new(give)).expect("the group is new");
    });

    // Act
    let without = rows(&fixture);
    is_there.set(true);
    let with = rows(&fixture);

    // Assert
    assert_eq!((without.len(), with.len()), (EXPECTED_ROWS.len(), EXPECTED_ROWS.len() + 2));
    let place = with.iter().position(|row| text(row, "label") == "Test Watch").unwrap_or_default();
    let around: Vec<&str> =
        with.iter().skip(place.saturating_sub(2)).take(5).map(|row| if text(row, "kind") == "separator" { "-" } else { text(row, "label") }).collect();
    assert_eq!(around, ["Breakpoint", "-", "Test Watch", "-", "Run To Cursor"]);
}
