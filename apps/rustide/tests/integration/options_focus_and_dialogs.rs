//! Hostile-input tests for what an agent's other commands do while the options window is open (OPTIONS-005, OPTIONS-082): they neither reach the box in
//! which the user types nor put a dialog over the window. A person's actions come from [`EditShell::run`] and the keyboard, an agent's from
//! [`answer_request`], which is the one way in.

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
};

use gpui::{Modifiers, VisualTestContext};
use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_commands::CommandOrigin;
use rustide_user_interface::{CommandDispatcher, READ_THE_CLIPBOARD, SettingsRegistry};
use serde_json::{Value, json};

use crate::edit_shell::EditShell;

/// The page of the window that has a box for a number.
const PAGE: &str = "environment.general";

/// The setting of that box.
const ITEM_COUNT: &str = "environment.recent-item-count";

/// The debug selector of that box.
const ITEM_COUNT_BOX: &str = "options-box-environment.recent-item-count";

/// Creates the workbench with its settings started, whose file does not exist yet, and a document open.
///
/// # Errors
///
/// Returns why the workbench could not be created or the document not be written.
fn workbench() -> Result<EditShell, Box<dyn Error>> {
    let shell = EditShell::new()?;
    let folder = shell.folder().join("settings");
    shell.context.update(|app| SettingsRegistry::start(app, Some(folder)));
    shell.settle();
    shell.open("Sample.txt", "some text\nand more\n")?;
    shell.settle();
    Ok(shell)
}

/// Opens the options window at [`PAGE`] as a person does, and returns its window on the screen.
///
/// # Errors
///
/// Returns that no window opened.
fn open_options(shell: &EditShell) -> Result<VisualTestContext, Box<dyn Error>> {
    let before = shell.context.windows();
    let opened = shell.run("tools.options", &[("page", PAGE)]);
    let handle = shell.context.windows().into_iter().find(|handle| !before.contains(handle)).ok_or_else(|| format!("no window opened: {opened:?}"))?;
    let window = VisualTestContext::from_window(handle, &shell.context);
    window.run_until_parked();
    Ok(window)
}

/// Types `text` into the box of [`ITEM_COUNT`] in place of what it holds, as a person does, and returns whether the box is drawn.
fn type_item_count(window: &mut VisualTestContext, text: &str) -> bool {
    let Some(bounds) = window.debug_bounds(ITEM_COUNT_BOX) else { return false };
    window.simulate_click(bounds.center(), Modifiers::none());
    window.run_until_parked();
    window.simulate_keystrokes("ctrl-a");
    window.simulate_input(text);
    window.run_until_parked();
    true
}

/// Returns the value that the window shows for [`ITEM_COUNT`], or null.
fn shown_item_count(shell: &EditShell) -> Value {
    let contents = shell.state("options.window").get("contents").and_then(Value::as_array).cloned().unwrap_or_default();
    contents.iter().find(|item| item.get("setting") == Some(&json!(ITEM_COUNT))).and_then(|item| item.get("value")).cloned().unwrap_or_default()
}

/// Runs the command `id` without arguments as an agent that has no permission.
fn run_as_an_agent(shell: &EditShell, id: &str) -> RunOutcome {
    let request = AutomationRequest::RunCommand { command: id.to_owned(), arguments: BTreeMap::new() };
    let response = shell.context.update(|app| answer_request(request, app));
    shell.context.run_until_parked();
    match response {
        AutomationResponse::CommandRun { outcome } => outcome,
        AutomationResponse::Commands { .. } | AutomationResponse::States { .. } | AutomationResponse::State { .. } | AutomationResponse::Error { .. } => {
            RunOutcome::UnknownCommand
        }
    }
}

/// Runs the command `id` without arguments as an agent for which the user has switched on Read the Clipboard and no other permission.
fn run_as_an_agent_that_reads_the_clipboard(shell: &EditShell, id: &str) -> RunOutcome {
    let request = AutomationRequest::RunCommand { command: id.to_owned(), arguments: BTreeMap::new() };
    let response = shell.context.update(|app| {
        let names_on = BTreeSet::from([READ_THE_CLIPBOARD.name]);
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, |agent_app| answer_request(request, agent_app))
    });
    shell.context.run_until_parked();
    match response {
        AutomationResponse::CommandRun { outcome } => outcome,
        AutomationResponse::Commands { .. } | AutomationResponse::States { .. } | AutomationResponse::State { .. } | AutomationResponse::Error { .. } => {
            RunOutcome::UnknownCommand
        }
    }
}

/// Covers OPTIONS-082. Undo, Redo, Delete and Cut of an agent act on the number box in which the user types, and what they leave in it becomes the user's
/// choice, which OK then puts in force.
#[test]
fn answer_request_when_an_agents_command_goes_by_the_focus_in_a_number_box_should_leave_the_box_to_the_user() {
    /// What the user presses after typing, and the commands that the agent runs then.
    const CASES: [(Option<&str>, &[&str]); 4] =
        [(None, &["edit.undo"]), (Some("ctrl-z"), &["edit.redo"]), (None, &["edit.select-all", "edit.delete"]), (None, &["edit.select-all", "edit.cut"])];
    let mut reached = Vec::new();
    for (keys, commands) in CASES {
        // Arrange
        let shell = workbench().expect("the workbench opens");
        let mut options = open_options(&shell).expect("a person can open the window");
        let is_typed = type_item_count(&mut options, "7") && shown_item_count(&shell) == json!(7);
        if let Some(keys) = keys {
            options.simulate_keystrokes(keys);
            options.run_until_parked();
        }
        let before = shell.state("options.window");

        let value_before = shown_item_count(&shell);

        // Act
        let have_run: Vec<bool> = commands.iter().map(|id| matches!(run_as_an_agent(&shell, id), RunOutcome::Completed { .. })).collect();
        options.run_until_parked();

        // Assert
        assert!(is_typed, "the user's typing reaches the box");
        if shell.state("options.window") != before {
            reached.push(format!("{commands:?}: the box holds {} and not {value_before}; the commands have run: {have_run:?}", shown_item_count(&shell)));
        }
    }
    assert_eq!(reached, Vec::<String>::new(), "commands of an agent have acted on the box of the user");
}

/// Covers OPTIONS-082. Paste of an agent that may read the clipboard puts what is on it into the number box in which the user types, and not into the
/// document, where it goes while the window is closed.
#[test]
fn answer_request_when_an_agent_that_reads_the_clipboard_pastes_with_the_focus_in_a_number_box_should_paste_into_the_document() {
    // Arrange
    let shell = workbench().expect("the workbench opens");
    let mut options = open_options(&shell).expect("a person can open the window");
    let is_typed = type_item_count(&mut options, "7") && shown_item_count(&shell) == json!(7);
    shell.copy_to_clipboard("3");
    let (window_before, text_before) = (shell.state("options.window"), shell.text());

    // Act
    let outcome = run_as_an_agent_that_reads_the_clipboard(&shell, "edit.paste");
    options.run_until_parked();

    // Assert
    assert!(is_typed, "the user's typing reaches the box");
    assert_eq!(shell.state("options.window"), window_before, "the paste ended as {outcome:?}, and the box holds {}", shown_item_count(&shell));
    assert!(matches!(outcome, RunOutcome::Completed { .. }), "the paste ended as {outcome:?}");
    assert_eq!(shell.text().len(), text_before.len() + 1, "the document holds what was on the clipboard: {:?}", shell.text());
}

/// Covers OPTIONS-005. Go To Line of an agent opens its dialog over the options window, where it takes the keys that the user types.
#[test]
fn answer_request_when_an_agents_command_would_open_a_dialog_should_say_that_the_window_is_open() {
    // Arrange
    let shell = workbench().expect("the workbench opens");
    let at_first = shell.context.windows().len();
    let while_closed = run_as_an_agent(&shell, "edit.go-to-line");
    shell.settle();
    let with_the_dialog = shell.context.windows().len();
    shell.run("edit.cancel-go-to-line", &[]);
    shell.settle();
    let _options = open_options(&shell).expect("a person can open the window");
    let (window_before, windows) = (shell.state("options.window"), shell.context.windows());

    // Act
    let outcome = run_as_an_agent(&shell, "edit.go-to-line");
    shell.settle();

    // Assert
    assert!(matches!(while_closed, RunOutcome::Completed { .. }) && with_the_dialog > at_first, "the command opens a dialog: {while_closed:?}");
    assert_eq!(windows.len(), at_first + 1, "the dialog was closed before the options window opened");
    let windows_after = shell.context.windows();
    assert!(
        matches!(&outcome, RunOutcome::Failed { message } if message.contains("Options")) && windows_after == windows,
        "the command ended as {outcome:?}, and {} windows are open where {} were",
        windows_after.len(),
        windows.len()
    );
    assert_eq!(shell.state("options.window"), window_before);
}
