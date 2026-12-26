//! Behavior tests for what an agent gets of the console window of a debugged program (specs/debugger/running-and-stepping.md, DEBUGRUN-149 with DEBUGRUN-082
//! and DEBUGRUN-078; MCPOPTIONS-043; MCPOPTIONS-066): what the window shows only with Read Program Output, no way to type into it, and no window without Run
//! Programs.

use std::collections::BTreeSet;

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_debug_adapter::fixtures::{FakeDebugAdapter, FakeDebuggedProgram};
use rustide_debug_console::{ConsoleEvent, fixtures::FakeConsoleWindow};
use rustide_host_protocol::BuildOutcome;
use rustide_user_interface::{CommandDispatcher, READ_PROGRAM_OUTPUT, RUN_PROGRAMS, StatePart, StateRegistry, fixtures::switch_agent_permissions_off};
use serde_json::{Value, json};

use crate::{
    console_shell::{CONSOLE_STATE, ConsoleShell},
    debugging_shell::{START, is_refused},
};

/// What the user types into the window or the program writes there, and an agent must not read.
const SECRET: &str = "password-7413-of-the-shop";

/// Runs `work` as an agent does for whom exactly the permissions called `names_on` are on.
fn for_agent<T>(shell: &ConsoleShell, names_on: &[&'static str], work: impl FnOnce(&mut App) -> T) -> T {
    let given: BTreeSet<&'static str> = names_on.iter().copied().collect();
    let context = &shell.debugging.shell.context;
    let result = context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), given, work));
    context.run_until_parked();
    result
}

/// Returns what an agent with the permissions `names_on` reads in the state `id`, as a whole and in parts.
fn read_as_agent(shell: &ConsoleShell, names_on: &[&'static str], id: &str) -> Value {
    for_agent(shell, names_on, |app| {
        let parts = [StatePart::default(), StatePart::new(Some(1), Some(1))];
        json!([StateRegistry::read(app, id), parts.map(|part| StateRegistry::read_part(app, id, part))])
    })
}

/// Returns the names of every permission but Read Program Output.
fn every_other_permission(shell: &ConsoleShell) -> Vec<&'static str> {
    let permissions = shell.debugging.shell.context.read(CommandDispatcher::permissions);
    permissions.iter().map(|permission| permission.name).filter(|&name| name != READ_PROGRAM_OUTPUT.name).collect()
}

/// Returns the ids of all states.
fn state_ids(shell: &ConsoleShell) -> Vec<&'static str> {
    shell.debugging.shell.context.read(|app| StateRegistry::states(app).into_iter().map(|(id, _)| id).collect())
}

/// Returns whether a person reads `text` in the state of the window.
fn person_reads(shell: &ConsoleShell, text: &str) -> bool {
    shell.debugging.shell.wait_until_shown(|waiting| waiting.state(CONSOLE_STATE).get("lines").is_some_and(|lines| lines.to_string().contains(text)))
}

/// Starts a program as a person does, whose window shows [`SECRET`], and waits until the person reads it in the state.
///
/// # Errors
///
/// Returns what did not happen.
fn shell_with_secret() -> Result<(ConsoleShell, FakeConsoleWindow, FakeDebuggedProgram), String> {
    let shell = ConsoleShell::new(FakeDebugAdapter::answering())?;
    let (window, program) = shell.start_with_window()?;
    window.tell(ConsoleEvent::ProgramMoved);
    window.show(&["Name?", SECRET]);
    let is_read = person_reads(&shell, SECRET);
    if is_read { Ok((shell, window, program)) } else { Err(format!("a person does not read the window: {}", shell.debugging.shell.state(CONSOLE_STATE))) }
}

/// Covers DEBUGRUN-149 and DEBUGRUN-082: without the permission no state gives an agent anything that the window shows, whatever else is on, neither while the
/// program runs nor when it has ended and the window waits for Enter. The state of the window names the permission instead, and has no lines.
#[test]
fn states_when_the_permission_is_off_should_hold_nothing_that_the_window_shows() {
    // Arrange
    let (shell, _window, program) = shell_with_secret().expect("the window shows something");
    let others = every_other_permission(&shell);

    for has_ended in [false, true] {
        if has_ended {
            program.exit(0);
            assert!(shell.debugging.wait_for_session("stopped"), "the session does not end");
            assert!(person_reads(&shell, SECRET), "a person does not read the window that waits for Enter");
        }
        for names_on in [&[][..], &others] {
            // Act
            let reads: Vec<(&str, String)> = state_ids(&shell).into_iter().map(|id| (id, read_as_agent(&shell, names_on, id).to_string())).collect();
            let console = for_agent(&shell, names_on, |app| StateRegistry::read(app, CONSOLE_STATE)).unwrap_or_default();

            // Assert
            let leaks: Vec<&str> = reads.iter().filter(|(_, text)| text.contains(SECRET)).map(|(id, _)| *id).collect();
            assert_eq!(leaks, Vec::<&str>::new(), "states that tell it, ended: {has_ended}");
            let withheld = console.get("withheld").and_then(Value::as_str).unwrap_or_default();
            assert!(withheld.contains(READ_PROGRAM_OUTPUT.name), "the permission is not named: {console}");
            assert_eq!((console.get("lines"), console.get("isOpen")), (None, Some(&json!(true))), "{console}");
        }
    }
}

/// Covers DEBUGRUN-149: without the permission an agent does not learn that something was written either, nor how much: everything that it reads of the window
/// stays the same.
#[test]
fn console_when_the_permission_is_off_should_not_tell_that_something_was_written() {
    // Arrange
    let (shell, window, _program) = shell_with_secret().expect("the window shows something");
    let before = read_as_agent(&shell, &[], CONSOLE_STATE);
    let many: Vec<String> = (0..100).map(|number| format!("line {number}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();

    // Act
    window.show(&many);
    let is_read = person_reads(&shell, "line 99");
    let after_much = read_as_agent(&shell, &[], CONSOLE_STATE);
    window.show(&[]);
    let is_empty = shell.debugging.shell.wait_until_shown(|waiting| waiting.state(CONSOLE_STATE).get("lines") == Some(&json!([])));
    let after_nothing = read_as_agent(&shell, &[], CONSOLE_STATE);

    // Assert
    assert!(is_read && is_empty, "the state does not follow the window");
    assert!(before.to_string().contains(READ_PROGRAM_OUTPUT.name), "nothing is withheld: {before}");
    assert_eq!(after_much, before);
    assert_eq!(after_nothing, before);
}

/// Covers DEBUGRUN-149: with the permission an agent reads what a person reads, and it is asked for at each read.
#[test]
fn console_when_the_permission_is_on_should_be_read_by_an_agent_until_it_is_off_again() {
    // Arrange
    let (shell, _window, _program) = shell_with_secret().expect("the window shows something");

    // Act
    let allowed = for_agent(&shell, &[READ_PROGRAM_OUTPUT.name], |app| StateRegistry::read(app, CONSOLE_STATE)).unwrap_or_default();
    let afterwards = read_as_agent(&shell, &[], CONSOLE_STATE).to_string();

    // Assert
    assert_eq!(allowed, shell.debugging.shell.state(CONSOLE_STATE));
    assert_eq!(allowed.get("lines"), Some(&json!(["Name?", SECRET])));
    assert_eq!(allowed.get("startNumber"), shell.debugging.newest_start().get("number"));
    assert!(!afterwards.contains(SECRET), "still told: {afterwards}");
}

/// Covers DEBUGRUN-149: why there is no window is told without a permission, as a person reads it.
#[test]
fn console_when_the_window_could_not_be_opened_should_tell_an_agent_why_without_a_permission() {
    // Arrange
    let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
    shell.consoles.fail("the console host is missing");
    shell.debugging.start_running().expect("the program runs");
    shell.wait_for_open(false);

    // Act
    let state = for_agent(&shell, &[], |app| StateRegistry::read(app, CONSOLE_STATE)).unwrap_or_default();

    // Assert
    assert_eq!(state, shell.debugging.shell.state(CONSOLE_STATE), "an agent reads something else than a person");
    assert!(state.get("reason").and_then(Value::as_str).is_some_and(|reason| reason.contains("the console host is missing")), "{state}");
}

/// Covers DEBUGRUN-149: typing into the window is not offered. The description of the state says so, and no command has to do with the window.
#[test]
fn commands_when_listed_should_have_none_that_types_into_the_window() {
    // Arrange
    let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");

    // Act
    let commands = shell.debugging.shell.context.read(CommandDispatcher::commands);
    let states = shell.debugging.shell.context.read(StateRegistry::states);

    // Assert
    let about_consoles: Vec<String> = commands.iter().map(|command| command.id.to_string()).filter(|id| id.contains("console")).collect();
    assert_eq!(about_consoles, Vec::<String>::new());
    let description = states.into_iter().find(|(id, _)| *id == CONSOLE_STATE).map(|(_, description)| description.to_owned());
    assert!(description.as_ref().is_some_and(|text| text.contains("type")), "the state does not say that nobody can type: {description:?}");
}

/// Covers DEBUGRUN-149 with DEBUGRUN-078: an agent without Run Programs opens no window.
#[test]
fn start_when_an_agent_may_not_run_programs_should_open_no_window() {
    // Arrange
    let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
    let every_other: Vec<&'static str> = every_other_permission(&shell).into_iter().filter(|&name| name != RUN_PROGRAMS.name).collect();

    // Act
    let outcome = for_agent(&shell, &every_other, |app| CommandDispatcher::run(CommandId::new(START), &CommandArguments::default(), app));
    shell.debugging.shell.settle();

    // Assert
    assert!(is_refused(&outcome), "{outcome:?}");
    assert_eq!(shell.consoles.asked(), Vec::<String>::new());
}

/// Covers DEBUGRUN-149 with MCPOPTIONS-066: Run Programs is on until the process of the build has started and off when the build has ended. No window opens
/// and no debugger starts, and the start says that it did not run.
#[test]
fn start_when_running_programs_is_off_again_after_the_build_should_open_no_window() {
    // Arrange
    let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
    shell.debugging.let_agents_run_programs();
    let outcome = shell.debugging.run_as_agent(START);
    let mut build = shell.debugging.started_build(&outcome).expect("the build starts");

    // Act
    shell.debugging.shell.context.update(|app| switch_agent_permissions_off(app, &[RUN_PROGRAMS.name]));
    build.send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).expect("the build is followed");
    let is_given_up = shell.debugging.shell.wait_until_shown(|_| shell.debugging.newest_start().get("state") == Some(&json!("notStarted")));

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!((shell.consoles.asked().len(), shell.debugging.fake_adapter.start_count()), (0, 0), "windows and debuggers");
    assert!(is_given_up, "the start goes on: {}", shell.debugging.newest_start());
}
