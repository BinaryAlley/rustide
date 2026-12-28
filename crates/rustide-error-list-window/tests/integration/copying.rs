//! Integration tests for copying entries (ERRORLIST-045).

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::CommandDispatcher;
use rustide_workspace::{ErrorListEntry, Severity};

use crate::error_list_shell::{COPY, ErrorListShell, ORDERS, click, homeless, located, press, row_selector};

/// The command of the context menu's row "Copy Row".
const COPY_ROW: &str = "error-list.copy-row";

/// Returns the text on the clipboard.
fn copied(shell: &ErrorListShell) -> Option<String> {
    shell.context.read_from_clipboard()?.text()
}

/// Returns the shell with an error in a file, whose message has two lines and a tab, and a message without anything else.
fn shell() -> Result<ErrorListShell, String> {
    ErrorListShell::with_entries([located(Severity::Error, "Shop", ORDERS, 12, "first line\r\nsecond\tline"), homeless(Severity::Message, "a hint")])
}

/// Covers ERRORLIST-045: one entry is one line with the visible columns behind tabs, and what is in a cell breaks neither the line nor the columns.
#[test]
fn copy_when_one_entry_is_selected_should_copy_the_visible_columns_in_one_line() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let mut window = shell.open_window();
    click(&mut window, row_selector(0));

    // Act
    press(&mut window, "ctrl-c");

    // Assert
    assert_eq!(copied(&shell).as_deref(), Some("Error\tCS0103\tfirst line second line\tShop\tOrders.cs\t12"));
}

/// Covers ERRORLIST-045: several entries are copied in the order shown, under a line with the headings, with the columns in the order of the user.
#[test]
fn copy_when_several_entries_are_selected_should_begin_with_the_headings() {
    // Arrange
    let shell = shell().expect("the shell can be set up");
    shell.run("error-list.sort", &[("column", "severity"), ("direction", "down")]);
    shell.run("error-list.move-column", &[("column", "line"), ("before", "code")]);
    shell.run("error-list.select-all", &[]);

    // Act
    let outcome = shell.run(COPY, &[]);

    // Assert
    let expected = "Severity\tLine\tCode\tDescription\tProject\tFile\nMessage\t\t\ta hint\t\t\nError\t12\tCS0103\tfirst line second line\tShop\tOrders.cs";
    assert_eq!((outcome, copied(&shell).as_deref()), (CommandOutcome::Completed, Some(expected)));
}

/// Covers ERRORLIST-045: Copy Row takes the entry selected last with everything that is known of it, the full path included, or the one that is named.
#[test]
fn copy_row_when_run_should_copy_every_field_of_one_entry() {
    // Arrange
    let mut shell = shell().expect("the shell can be set up");
    let hint = shell.id_of("a hint");
    let mut window = shell.open_window();
    press(&mut window, "ctrl-a");
    click(&mut window, row_selector(0));

    // Act
    press(&mut window, "ctrl-shift-c");
    let of_selected = copied(&shell).unwrap_or_default();
    let outcome = shell.run(COPY_ROW, &[("entry", &hint)]);

    // Assert
    let fields: Vec<&str> = of_selected.split('\t').collect();
    for field in ["Error", "CS0103", "first line second line", "Shop", ORDERS, "12", "1", "Build"] {
        assert!(fields.contains(&field), "field: {field}, copied: {fields:?}");
    }
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(copied(&shell).is_some_and(|text| text.contains("a hint") && !text.contains('\n')));
}

/// Covers ERRORLIST-045: without a selected entry there is nothing to copy, and the clipboard keeps what is on it.
#[test]
fn copy_when_nothing_is_selected_should_leave_the_clipboard() {
    // Arrange
    let shell = shell().expect("the shell can be set up");

    for command in [COPY, COPY_ROW] {
        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        assert_ne!(outcome, CommandOutcome::Completed, "command: {command}");
        assert_eq!(copied(&shell), None, "command: {command}");
    }
    assert!(matches!(shell.run(COPY_ROW, &[("entry", "999999")]), CommandOutcome::Failed { message } if message.contains("999999")));
}

/// Covers MCPOPTIONS-054: an agent does not get a description by copying that it is not told.
#[test]
fn copy_when_an_agent_copies_should_leave_out_what_it_is_not_told() {
    // Arrange
    let closed = if cfg!(windows) { "C:/shop/.git/Hooks.cs" } else { "/shop/.git/Hooks.cs" };
    let secret = ErrorListEntry { code: None, ..located(Severity::Error, "Shop", closed, 1, "secret-8812") };
    let shell = ErrorListShell::with_entries([secret, located(Severity::Error, "Shop", ORDERS, 2, "open-3301")]).expect("the shell can be set up");
    shell.run("error-list.select-all", &[]);

    for command in [COPY, COPY_ROW] {
        // Act
        shell.context.update(|app| {
            CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |run_app| {
                CommandDispatcher::run(CommandId::new(command), &CommandArguments::default(), run_app)
            })
        });

        // Assert
        let text = copied(&shell).unwrap_or_default();
        assert!(!text.is_empty() && !text.contains("secret-8812"), "command: {command}, copied: {text}");
    }
}
