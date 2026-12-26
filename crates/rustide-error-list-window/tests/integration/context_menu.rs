//! Integration tests for the context menu of the Error List's window (ERRORLIST-046, ERRORLIST-045, ERRORLIST-063).

use gpui::{Modifiers, MouseButton, VisualTestContext};
use rustide_commands::{AgentAccess, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, RUN_PROGRAMS};
use rustide_workspace::Severity;
use serde_json::{Value, json};

use crate::error_list_shell::{COPY, ErrorListShell, click, heading_selector, homeless, press, press_on, text_in};

/// Clicks the element with the debug selector `selector` with the right mouse button.
fn right_click(window: &mut VisualTestContext, selector: &'static str) {
    press_on(window, selector, MouseButton::Right, Modifiers::none(), 1);
}

/// Returns the shell with the entries `first` and `second`, and its window.
fn shell_and_window() -> Result<(ErrorListShell, VisualTestContext), String> {
    let mut shell = ErrorListShell::with_entries([homeless(Severity::Error, "first"), homeless(Severity::Error, "second")])?;
    let window = shell.open_window();
    Ok((shell, window))
}

/// Covers ERRORLIST-046 and NOTDONE-006: the rows in their order with their shortcuts. All of them are of later stages, so all are in the red.
#[test]
fn context_menu_when_read_should_list_the_rows_of_the_spec() {
    // Arrange
    let shell = ErrorListShell::new().expect("the shell can be set up");

    // Act
    let rows = shell.window_state("contextMenu").as_array().cloned().unwrap_or_default();

    // Assert
    let listed: Vec<Value> = rows
        .iter()
        .map(|row| json!([row.get("kind"), text_in(row, "command"), text_in(row, "label"), text_in(row, "shortcut"), row.get("isImplemented")]))
        .collect();
    let separator = json!(["separator", "", "", "", null]);
    let expected = [
        json!(["submenu", "", "Show Columns", "", false]),
        json!(["submenu", "", "Grouping", "", false]),
        separator.clone(),
        json!(["command", COPY, "Copy", "Ctrl+C", false]),
        json!(["command", "error-list.copy-row", "Copy Row", "Ctrl+Shift+C", false]),
        json!(["command", "error-list.show-help", "Show Error Help", "F1", false]),
        separator,
        json!(["command", "error-list.next-entry", "Next Error", "Ctrl+Shift+F12", false]),
        json!(["command", "error-list.previous-entry", "Previous Error", "", false]),
    ];
    assert_eq!(listed, expected);
}

/// Covers ERRORLIST-046: an entry and a heading open the same menu, which Esc closes.
#[test]
fn right_click_when_on_an_entry_or_a_heading_should_open_the_menu() {
    // Arrange
    let (shell, mut window) = shell_and_window().expect("the shell can be set up");

    for selector in [shell.row_of("second"), heading_selector("description"), heading_selector("severity")] {
        let before = (shell.window_state("isContextMenuOpen"), window.debug_bounds("menu-0").is_some());

        // Act
        right_click(&mut window, selector);
        let opened = (shell.window_state("isContextMenuOpen"), window.debug_bounds("menu-0").is_some());
        press(&mut window, "escape");

        // Assert
        let closed = (shell.window_state("isContextMenuOpen"), window.debug_bounds("menu-0").is_some());
        assert_eq!([before, opened, closed], [(json!(false), false), (json!(true), true), (json!(false), false)], "selector: {selector}");
    }
}

/// Covers ERRORLIST-025 and ERRORLIST-046: the menu is for what is selected, so opening it on one of several selected entries keeps them all.
#[test]
fn right_click_when_on_one_of_several_selected_entries_should_keep_them_selected() {
    // Arrange
    let (shell, mut window) = shell_and_window().expect("the shell can be set up");
    click(&mut window, shell.row_of("first"));
    press(&mut window, "ctrl-a");

    // Act
    right_click(&mut window, shell.row_of("second"));

    // Assert
    assert_eq!(shell.window_state("isContextMenuOpen"), json!(true));
    assert_eq!(shell.selected(), ["first", "second"]);
}

/// Covers ERRORLIST-025: a right click on an entry that is not selected selects it and no other.
#[test]
fn right_click_when_on_an_entry_that_is_not_selected_should_select_only_it() {
    // Arrange
    let added = ["first", "second", "third"].map(|description| homeless(Severity::Error, description));
    let mut shell = ErrorListShell::with_entries(added).expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.select("first", "only");
    shell.select("second", "toggle");
    let before = shell.selected();

    // Act
    right_click(&mut window, shell.row_of("third"));

    // Assert
    assert_eq!(before, ["first", "second"]);
    assert_eq!((shell.selected(), shell.window_state("isContextMenuOpen")), (vec!["third".to_owned()], json!(true)));
}

/// Covers ERRORLIST-046 and AGENTS.md rule 30: the rows say that they do nothing yet, and the clipboard keeps what is on it.
#[test]
fn run_when_a_row_is_of_a_later_stage_should_say_that_it_is_not_implemented() {
    // Arrange
    let (shell, mut window) = shell_and_window().expect("the shell can be set up");
    shell.select("first", "only");

    for command in [COPY, "error-list.copy-row", "error-list.show-help", "error-list.next-entry", "error-list.previous-entry"] {
        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "command: {command}, outcome: {outcome:?}");
    }
    press(&mut window, "ctrl-c");
    press(&mut window, "ctrl-shift-c");
    assert!(shell.context.read_from_clipboard().is_none(), "something was copied");
    assert_eq!(shell.selected(), ["first"]);
}

/// Covers ERRORLIST-063 and BUILDBASE-055: every command is harmless for an agent but the one that starts the browser.
#[test]
fn commands_when_registered_should_need_a_permission_only_for_the_browser() {
    // Arrange
    let shell = ErrorListShell::new().expect("the shell can be set up");

    // Act
    let commands = shell.context.read(CommandDispatcher::commands);

    // Assert
    let show_help = CommandId::new("error-list.show-help");
    let of_list: Vec<_> = commands.iter().filter(|command| command.id.as_str().starts_with("error-list.")).collect();
    assert!(of_list.iter().any(|command| command.id == show_help), "{show_help} is not registered");
    for command in of_list {
        let (id, access) = (command.id, command.agent_access);
        if id == show_help {
            assert!(
                matches!(access, AgentAccess::NeedsPermissions(needs) if needs.iter().any(|need| need.permission() == &RUN_PROGRAMS)),
                "access: {access:?}"
            );
        } else {
            assert_eq!(access, AgentAccess::Harmless, "command: {id}");
        }
    }
}

/// Covers ERRORLIST-046 and CTXMENU-010: Shift+F10 and the menu key open the menu for the selected entry.
#[test]
fn context_menu_when_opened_with_the_keyboard_should_be_for_the_selected_entry() {
    for key in ["shift-f10", "menu"] {
        // Arrange
        let (shell, mut window) = shell_and_window().expect("the shell can be set up");
        click(&mut window, shell.row_of("second"));

        // Act
        press(&mut window, key);

        // Assert
        let is_drawn = window.debug_bounds("menu-0").is_some();
        assert_eq!((shell.window_state("isContextMenuOpen"), is_drawn, shell.selected()), (json!(true), true, vec!["second".to_owned()]), "case: {key}");
    }
}
