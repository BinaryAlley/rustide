//! Integration tests for building in the [`Workbench`], as automation sees it.

use std::{collections::BTreeMap, path::PathBuf};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_workspace::HostLaunchOptions;
use serde_json::json;

use crate::{
    edit_shell::{EditShell, Place},
    workbench::git_that_reads_nothing,
};

/// Covers BUILDBASE-050, OUTPUT-060, ERRORLIST-060, BUILD-070 and BUILD-071: what stage 1 brings can be run and read, and the states that grow are read in
/// parts.
#[test]
fn create_when_called_should_offer_building_to_automation() {
    // Arrange
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let _workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");

    // Act
    let commands = context.update(|app| answer_request(AutomationRequest::ListCommands, app));
    let states = context.update(|app| answer_request(AutomationRequest::ListStates, app));

    // Assert
    let AutomationResponse::Commands { commands } = commands else { panic!("unexpected response: {commands:?}") };
    for id in [
        "build.build-solution",
        "build.cancel",
        "output.select-source",
        "output.go-to-message",
        "error-list.open-entry",
        "error-list.select-entry",
        "error-list.toggle-errors",
        "error-list.toggle-warnings",
        "error-list.toggle-messages",
    ] {
        assert!(commands.iter().any(|command| command.id == id && command.is_implemented), "{id} is missing or not implemented");
    }
    let AutomationResponse::States { states } = states else { panic!("unexpected response: {states:?}") };
    for (id, is_long) in [("build.status", false), ("build.projects", true), ("output.text", true), ("error-list.entries", true)] {
        let found = states.iter().find(|state| state.id == id).map(|state| state.is_long);
        assert_eq!(found, Some(is_long), "state: {id}");
    }
}

/// Covers BUILDBASE-054 and BUILD-032: an agent is told which permission is missing, before anything else is looked at, and nothing has happened. Cancelling
/// needs none, so there it learns that no build runs.
#[test]
fn answer_request_when_an_agent_may_not_run_programs_should_start_no_build() {
    // Arrange
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let _workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let run = |command: &str| {
        let request = AutomationRequest::RunCommand { command: command.to_owned(), arguments: BTreeMap::new() };
        let response = context.update(|app| answer_request(request, app));
        let AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } } = response else { panic!("unexpected response: {response:?}") };
        message
    };

    // Act
    let [building, cancelling] = ["build.build-solution", "build.cancel"].map(run);

    // Assert
    assert!(building.contains("Run Programs"), "the missing permission is not named: {building}");
    assert!(!cancelling.contains("permission"), "cancelling needs no permission: {cancelling}");
    context.run_until_parked();
    let request = AutomationRequest::ReadState { state: "build.status".to_owned(), start: None, count: None };
    let status = context.update(|app| answer_request(request, app));
    let AutomationResponse::State { value, .. } = status else { panic!("unexpected response: {status:?}") };
    assert_eq!((&value["isRunning"], &value["current"]), (&json!(false), &json!(null)));
}

/// Covers STARTBAR-041, STARTBAR-043 and BUILDBASE-054: an agent that starts the program without the debugger is told which permission is missing, before
/// anything else is looked at, and nothing has happened: no start is listed, none waits for its build, and no build ran.
#[test]
fn answer_request_when_an_agent_may_not_run_programs_should_start_no_program() {
    // Arrange
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let _workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let read = |state: &str| {
        let request = AutomationRequest::ReadState { state: state.to_owned(), start: None, count: None };
        let response = context.update(|app| answer_request(request, app));
        let AutomationResponse::State { value, .. } = response else { panic!("unexpected response: {response:?}") };
        value
    };
    let request = AutomationRequest::RunCommand { command: "debug.start-without-debugging".to_owned(), arguments: BTreeMap::new() };

    // Act
    let response = context.update(|app| answer_request(request, app));

    // Assert
    let AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } } = response else { panic!("unexpected response: {response:?}") };
    assert!(message.contains("Run Programs"), "the missing permission is not named: {message}");
    context.run_until_parked();
    let starts = read("debug.starts");
    assert_eq!((&starts["isStarting"], &starts["starts"]), (&json!(false), &json!([])), "a start is listed or waiting: {starts}");
    let status = read("build.status");
    assert_eq!((&status["isRunning"], &status["current"]), (&json!(false), &json!(null)), "a build ran: {status}");
}

/// Covers BUILD-002: both shortcuts build, wherever the focus is. No other command may take them, such as the row of the solution's context menu (BUILD-005).
#[test]
fn simulate_keystrokes_when_a_shortcut_of_build_solution_is_pressed_should_start_a_build() {
    for (keys, place) in [("f6", Place::Document), ("f6", Place::Tree), ("ctrl-shift-b", Place::Document), ("ctrl-shift-b", Place::Tree)] {
        // Arrange
        let mut shell = EditShell::new().expect("the workbench opens");
        shell.open("notes.txt", "text").expect("the file opens");
        shell.focus(place);

        // Act
        shell.press(keys);

        // Assert
        let status = shell.state("build.status");
        assert_eq!(status.pointer("/current/number"), Some(&json!(1)), "case: {keys} in {place:?}: {status}");
    }
}
