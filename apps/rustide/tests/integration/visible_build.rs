//! Integration tests for what the person in front of the main window sees of a build, whoever started or cancelled it (BUILD-032, BUILD-050 to BUILD-054). The
//! host's program does not exist here, so every build fails as soon as its process should start.

use std::{
    collections::BTreeMap,
    thread,
    time::{Duration, Instant},
};

use gpui::{App, AppContext as _, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, Styled as _, Window, div};
use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, DockSide, StateRegistry, ToolWindowEntry, ToolWindowId, register_tool_window, tool_window};
use serde_json::{Value, json};

use crate::edit_shell::{EditShell, Place};

/// How long to wait for a build to end. It only guards against a test hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

/// The windows that a build brings forward, with their titles and the commands that show them.
const WINDOWS: [(ToolWindowId, &str, &str); 2] =
    [(ToolWindowId::new("output"), "Output", "view.output"), (ToolWindowId::new("error-list"), "Error List", "view.error-list")];

/// A tool window with nothing in it.
struct StandInWindow {
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for StandInWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for StandInWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus_handle)
    }
}

/// Closes the windows that a build brings forward. A window that the workbench does not have gets a stand-in first, so that these tests hold with the feature
/// that brings it and without.
///
/// # Errors
///
/// Returns why a stand-in could not be added.
pub(crate) fn close_windows(shell: &EditShell) -> Result<(), CommandError> {
    for (id, title, show) in WINDOWS {
        shell.context.update(|app| {
            if shell.workbench.docking.read(app).tool_window(id).is_some() {
                return Ok(());
            }
            let view = app.new(|context| StandInWindow { focus_handle: context.focus_handle() });
            let entry = ToolWindowEntry::new(title, &view, app);
            register_tool_window(app, &shell.workbench.docking, id, tool_window(entry, DockSide::Bottom), Command::new(CommandId::new(show), title))
        })?;
        shell.run("window.close-tool-window", &[("toolWindow", id.as_str())]);
    }
    Ok(())
}

/// Returns whether each window that a build brings forward is open.
fn open_windows(shell: &EditShell) -> [bool; 2] {
    WINDOWS.map(|(id, _, _)| shell.context.read(|app| shell.workbench.docking.read(app).layout().is_open(id)))
}

/// Lets the application work until no build runs and the status bar says `expected`, and returns whether that happened in time.
fn wait_for_status(shell: &EditShell, expected: &str) -> bool {
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        shell.context.run_until_parked();
        let is_running = shell.state("build.status").get("isRunning").cloned();
        if is_running == Some(json!(false)) && shell.state("shell.status-bar").get("text") == Some(&json!(expected)) {
            return true;
        }
        thread::park_timeout(Duration::from_millis(5));
        shell.context.executor().advance_clock(Duration::from_millis(5));
    }
    false
}

/// Covers BUILD-001, BUILD-004, BUILD-050 to BUILD-054 and BUILDBASE-004 in the real main window: a click on the first row of the Build menu builds, both
/// windows open, what is typed still goes into the document, the result stays while typing, and a click on it goes to the Error List.
#[test]
fn click_when_build_solution_is_chosen_in_the_menu_should_show_the_failed_build_while_the_user_types_on() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    close_windows(&shell).expect("the windows can be added");
    shell.open("Sample.txt", "text").expect("the file opens");
    shell.focus(Place::Document);
    let text = shell.text();
    let windows_before = open_windows(&shell);

    // Act
    let was_drawn = shell.click("menu-strip-Build") && shell.click("menu-0-row-0");
    let has_failed = wait_for_status(&shell, "Build failed, 1 error");
    let windows_after = open_windows(&shell);
    shell.window.simulate_input("x");
    shell.window.run_until_parked();
    let after_typing = (shell.text().len(), shell.state("shell.status-bar"));
    let was_result_drawn = shell.click("status-bar-message");

    // Assert
    assert!(was_drawn, "the menu or its row is not drawn");
    assert!(has_failed, "the status bar says: {}", shell.state("shell.status-bar"));
    assert_eq!((windows_before, windows_after), ([false; 2], [true; 2]));
    assert_eq!(after_typing.0, text.len() + 1, "the document lost the focus");
    assert_eq!(after_typing.1.get("text"), Some(&json!("Build failed, 1 error")), "typing is no message");
    assert!(was_result_drawn, "the result is not drawn");
    assert_eq!(shell.state("shell.docking").get("active"), Some(&json!("error-list")));
}

/// Covers BUILD-032 and BUILDBASE-054: an agent cancels the build that a person has just started, which needs no permission, and the person sees that as if
/// they had done it. An agent that may not run programs changes nothing that is shown by trying to build.
#[test]
fn answer_request_when_an_agent_works_on_the_build_of_a_person_should_show_it_to_the_person() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    close_windows(&shell).expect("the windows can be added");
    let ask = |command: &str, app: &mut App| {
        let response = answer_request(AutomationRequest::RunCommand { command: command.to_owned(), arguments: BTreeMap::new() }, app);
        if let AutomationResponse::CommandRun { outcome } = response { Some(outcome) } else { None }
    };
    let read = |app: &App| StateRegistry::read(app, "shell.status-bar").unwrap_or_default();

    // Act
    let (started, while_running, cancelled) = shell.context.update(|app| {
        let started = CommandDispatcher::run(CommandId::new("build.build-solution"), &CommandArguments::default(), app);
        // Nothing else gets a turn in between, so the build cannot have ended yet.
        (started, read(app), ask("build.cancel", app))
    });
    let has_ended = wait_for_status(&shell, "Build cancelled");
    let shown = (shell.state("shell.status-bar"), open_windows(&shell));
    let refused = shell.context.update(|app| ask("build.build-solution", app));
    shell.context.run_until_parked();

    // Assert
    assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
    let offers_to_cancel = while_running
        .get("items")
        .and_then(Value::as_array)
        .is_some_and(|items| items.iter().any(|item| (item.get("command"), item.get("isEnabled")) == (Some(&json!("build.cancel")), Some(&json!(true)))));
    assert!(offers_to_cancel, "{while_running}");
    assert!(matches!(cancelled, Some(RunOutcome::Completed { .. })), "{cancelled:?}");
    assert!(has_ended, "the status bar says: {}", shell.state("shell.status-bar"));
    assert!(matches!(refused, Some(RunOutcome::Failed { .. })), "{refused:?}");
    assert_eq!((shell.state("shell.status-bar"), open_windows(&shell)), shown);
}
