//! Behavior tests for the requirement in specs/debugger/running-and-stepping.md that the output "Debug" is sensitive (DEBUGRUN-082; ADR 0006, points 5 and 6):
//! what a debugged program writes reaches an agent only with the permission Read Program Output.
//!
//! The permission is named by its text everywhere here, so that these tests compile, and fail on what they assert, while it does not exist.

use std::collections::BTreeSet;

use gpui::{App, ClipboardItem};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_debug_adapter::fixtures::{FakeDebugAdapter, FakeDebuggedProgram};
use rustide_user_interface::{CommandDispatcher, RUN_PROGRAMS, StatePart, StateRegistry, register_mcp};
use serde_json::{Value, json};

use crate::debugging_shell::{DebuggingShell, START, told_by};

/// The permission that lets an agent read the output "Debug" (DEBUGRUN-082).
const READ_PROGRAM_OUTPUT: &str = "Read Program Output";

/// The state of the Output window's text (OUTPUT-060).
const OUTPUT_TEXT: &str = "output.text";

/// The state that lists the permissions (MCPOPTIONS-022).
const PERMISSIONS: &str = "mcp.permissions";

/// The command that chooses the output called `name`.
const SELECT_SOURCE: &str = "output.select-source";

/// The command that selects the whole text.
const SELECT_ALL: &str = "output.select-all";

/// The command that copies the selected text.
const COPY: &str = "output.copy";

/// The command that opens the place which a line names.
const GO_TO_MESSAGE: &str = "output.go-to-message";

/// What the program writes and an agent must not read.
const SECRET: &str = "password-7413-of-the-shop";

/// The path of a module, which is as private as what the program writes.
const SECRET_MODULE: &str = "/home-of-somebody/Private.dll";

/// What is on the clipboard before anything is copied.
const COPIED_BEFORE: &str = "nothing of the program";

/// Runs `work` as an agent does for whom exactly the permissions called `names_on` are on.
fn for_agent<T>(debugging: &DebuggingShell, names_on: &[&'static str], work: impl FnOnce(&mut App) -> T) -> T {
    let given: BTreeSet<&'static str> = names_on.iter().copied().collect();
    let result = debugging.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), given, work));
    debugging.shell.context.run_until_parked();
    result
}

/// Runs the command `id` with the argument `name` set to `value`, or without one when `name` is empty, for an agent with the permissions `names_on`.
fn run_as_agent(debugging: &DebuggingShell, names_on: &[&'static str], id: &'static str, (name, value): (&str, &str)) -> CommandOutcome {
    let arguments = if name.is_empty() { CommandArguments::default() } else { CommandArguments::default().with(name, value) };
    for_agent(debugging, names_on, |app| CommandDispatcher::run(CommandId::new(id), &arguments, app))
}

/// Returns what an agent with the permissions `names_on` reads in the state `id`, in every way of reading one: as a whole and in parts.
fn read_as_agent(debugging: &DebuggingShell, names_on: &[&'static str], id: &str) -> Value {
    for_agent(debugging, names_on, |app| {
        let parts = [StatePart::default(), StatePart::new(Some(1), Some(1)), StatePart::new(Some(30), Some(StatePart::MAXIMUM_COUNT))];
        json!([StateRegistry::read(app, id), parts.map(|part| StateRegistry::read_part(app, id, part))])
    })
}

/// Returns the names of every permission but the one for the output "Debug".
fn every_other_permission(debugging: &DebuggingShell) -> Vec<&'static str> {
    let permissions = debugging.shell.context.read(CommandDispatcher::permissions);
    permissions.iter().map(|permission| permission.name).filter(|&name| name != READ_PROGRAM_OUTPUT).collect()
}

/// Returns the entry of the permission `name` in the state `mcp.permissions`; null when there is none.
fn permission_entry(debugging: &DebuggingShell, name: &str) -> Value {
    let listed = debugging.shell.state(PERMISSIONS);
    listed.as_array().into_iter().flatten().find(|entry| entry.get("name") == Some(&json!(name))).cloned().unwrap_or_default()
}

/// Sets up the debugging shell with the states that tell what agents may do.
///
/// # Errors
///
/// Returns what could not be set up.
fn shell_with_permissions() -> Result<DebuggingShell, String> {
    let debugging = DebuggingShell::new()?;
    debugging.shell.context.update(register_mcp).map_err(|error| error.to_string())?;
    Ok(debugging)
}

/// Starts a program as a person does, which has loaded [`SECRET_MODULE`] and written [`SECRET`], and waits until the person sees both in the output "Debug".
///
/// # Errors
///
/// Returns what did not happen.
fn shell_with_secret() -> Result<(DebuggingShell, FakeDebuggedProgram), String> {
    let debugging = shell_with_permissions()?;
    let program = debugging.start_running()?;
    program.report("module", json!({"reason": "new", "module": {"id": 1, "name": "Private.dll", "path": SECRET_MODULE}}));
    program.write("stdout", &format!("{SECRET}\n"));
    debugging.shell.context.write_to_clipboard(ClipboardItem::new_string(COPIED_BEFORE.to_owned()));
    let sees_both = |lines: &[String]| [SECRET, SECRET_MODULE].iter().all(|secret| lines.iter().any(|line| line.contains(secret)));
    let is_written = debugging.shell.wait_until(|waiting| sees_both(&waiting.lines()));
    if is_written { Ok((debugging, program)) } else { Err(format!("the output does not show what was written: {:?}", debugging.shell.lines())) }
}

/// Returns the text on the clipboard.
fn clipboard(debugging: &DebuggingShell) -> String {
    debugging.shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default()
}

/// Returns whether `text` holds something of what the program wrote or loaded.
fn holds_a_secret(text: &str) -> bool {
    [SECRET, SECRET_MODULE].iter().any(|secret| text.contains(secret))
}

/// Covers DEBUGRUN-082 with MCPOPTIONS-022: the permission is one of the list, in the group of Run Programs, says what it covers, is off by default, and
/// counts as implemented because something that works asks for it.
///
/// What is missing: the permission.
#[test]
fn read_program_output_when_listed_should_be_in_the_group_of_run_programs_and_off() {
    // Arrange
    let debugging = shell_with_permissions().expect("the shell can be set up");

    // Act
    let entry = permission_entry(&debugging, READ_PROGRAM_OUTPUT);

    // Assert
    let run_programs = permission_entry(&debugging, RUN_PROGRAMS.name);
    assert!(!run_programs.is_null(), "Run Programs is not in the list");
    assert!(!entry.is_null(), "{READ_PROGRAM_OUTPUT} is not in the list of the permissions");
    assert_eq!(entry.get("group"), run_programs.get("group"));
    assert_eq!((entry.get("isOn"), entry.get("isImplemented")), (Some(&json!(false)), Some(&json!(true))), "{entry}");
    assert!(entry.get("description").and_then(Value::as_str).is_some_and(|description| !description.is_empty()), "{entry}");
}

/// Covers DEBUGRUN-082: without the permission no state gives an agent a text of the output "Debug", neither what the program wrote nor the path of a module,
/// whatever else is on for the agent. The state of the output says that the text is withheld and names the permission. A person reads everything.
///
/// What is wrong: `output.text` gives everybody the text.
#[test]
fn states_when_the_permission_is_off_should_hold_no_text_of_the_program_for_an_agent() {
    // Arrange
    let (debugging, _program) = shell_with_secret().expect("the program writes");
    let states: Vec<&'static str> = debugging.shell.context.read(|app| StateRegistry::states(app).into_iter().map(|(id, _)| id).collect());

    for names_on in [Vec::new(), every_other_permission(&debugging)] {
        // Act
        let reads: Vec<(&str, String)> = states.iter().map(|&id| (id, read_as_agent(&debugging, &names_on, id).to_string())).collect();

        // Assert
        let leaks: Vec<&str> = reads.iter().filter(|(_, text)| holds_a_secret(text)).map(|(id, _)| *id).collect();
        assert_eq!(leaks, Vec::<&str>::new(), "states that give the text to an agent with {names_on:?}");
        let output = reads.iter().find(|(id, _)| *id == OUTPUT_TEXT).map_or_default(|(_, text)| text.as_str());
        assert!(output.contains(READ_PROGRAM_OUTPUT), "the state does not name the permission: {output}");
    }
    assert!(debugging.shell.lines().iter().any(|line| line.contains(SECRET)), "a person does not read the output any more");
}

/// Covers DEBUGRUN-082: without the permission an agent does not learn how much the program has written either. What it reads in the state of the output, and
/// what looking for a line returns, is the same before the program writes fifty lines more and after.
///
/// What is wrong: `output.text` counts the lines for everybody, and looking for a line tells whether it is there.
#[test]
fn output_when_the_permission_is_off_should_not_tell_an_agent_how_much_was_written() {
    // Arrange
    let (debugging, program) = shell_with_secret().expect("the program writes");
    let look = || {
        run_as_agent(&debugging, &[], SELECT_ALL, ("", ""));
        let read = read_as_agent(&debugging, &[], OUTPUT_TEXT);
        (read, run_as_agent(&debugging, &[], GO_TO_MESSAGE, ("line", "40")))
    };
    let before = look();

    // Act
    program.write("stdout", &"one line more\n".repeat(50));
    let is_written = debugging.shell.wait_until(|waiting| waiting.lines().len() > 50);
    let after = look();

    // Assert
    assert!(is_written, "the output does not show what was written");
    assert_eq!(after.0, before.0, "the state tells that something was written");
    assert_eq!(after.1, before.1, "looking for a line tells whether it is there");
}

/// Covers DEBUGRUN-082: without the permission no command gives an agent a text of the output "Debug". Copying fails, names the permission and leaves the
/// clipboard as it was, whoever selected the text, and no other command of the output returns a text either. A person copies as always.
///
/// What is wrong: copying puts the text on the clipboard for everybody.
#[test]
fn commands_of_the_output_when_the_permission_is_off_should_give_no_text_of_the_program_to_an_agent() {
    // Arrange
    let (debugging, _program) = shell_with_secret().expect("the program writes");
    let names_on = every_other_permission(&debugging);
    debugging.shell.run(SELECT_ALL);

    // Act
    let copied_of_the_person = run_as_agent(&debugging, &names_on, COPY, ("", ""));
    let choosing = run_as_agent(&debugging, &names_on, SELECT_SOURCE, ("name", "Debug"));
    let selecting = run_as_agent(&debugging, &names_on, SELECT_ALL, ("", ""));
    let going = run_as_agent(&debugging, &names_on, GO_TO_MESSAGE, ("line", "0"));
    let copied_of_the_agent = run_as_agent(&debugging, &names_on, COPY, ("", ""));
    debugging.shell.settle();
    let copied = clipboard(&debugging);

    // Assert
    assert_eq!(copied, COPIED_BEFORE, "an agent copied the output");
    for outcome in [&copied_of_the_person, &copied_of_the_agent] {
        assert!(matches!(outcome, CommandOutcome::Failed { message } if message.contains(READ_PROGRAM_OUTPUT)), "copying does not say why: {outcome:?}");
    }
    let told = [&choosing, &selecting, &going, &copied_of_the_person, &copied_of_the_agent].map(told_by).join(" ");
    assert!(!holds_a_secret(&told), "a command returned the text: {told}");
    debugging.shell.run(SELECT_ALL);
    assert_eq!(debugging.shell.run(COPY), CommandOutcome::Completed);
    assert!(clipboard(&debugging).contains(SECRET), "a person cannot copy the output any more");
}

/// Covers DEBUGRUN-082: with the permission an agent reads and copies the output "Debug" as a person does, and nothing is said to be withheld. It counts at
/// each read, so afterwards an agent without it reads nothing again.
///
/// What is wrong: nothing is withheld without the permission.
#[test]
fn output_when_the_permission_is_on_should_be_read_and_copied_by_an_agent_until_it_is_off_again() {
    // Arrange
    let (debugging, _program) = shell_with_secret().expect("the program writes");
    let is_known = debugging.shell.context.read(CommandDispatcher::permissions).iter().any(|permission| permission.name == READ_PROGRAM_OUTPUT);

    // Act
    let allowed = read_as_agent(&debugging, &[READ_PROGRAM_OUTPUT], OUTPUT_TEXT).to_string();
    run_as_agent(&debugging, &[READ_PROGRAM_OUTPUT], SELECT_ALL, ("", ""));
    let copying = run_as_agent(&debugging, &[READ_PROGRAM_OUTPUT], COPY, ("", ""));
    let copied = clipboard(&debugging);
    let afterwards = read_as_agent(&debugging, &[], OUTPUT_TEXT).to_string();

    // Assert
    assert!(is_known, "{READ_PROGRAM_OUTPUT} is no permission");
    assert!(allowed.contains(SECRET) && allowed.contains(SECRET_MODULE), "the agent that may read the output does not: {allowed}");
    assert!(!allowed.contains(READ_PROGRAM_OUTPUT), "something is said to be withheld: {allowed}");
    assert_eq!(copying, CommandOutcome::Completed);
    assert!(copied.contains(SECRET), "the agent that may read the output cannot copy it: {copied:?}");
    assert!(!holds_a_secret(&afterwards), "the text is still given after the permission is off: {afterwards}");
}

/// Covers DEBUGRUN-082: only the output "Debug" is withheld. What the build wrote is read by an agent without a permission as before, also during a session
/// (OUTPUT-063).
#[test]
fn output_of_the_build_when_the_permission_is_off_should_be_read_by_an_agent() {
    // Arrange
    let (debugging, _program) = shell_with_secret().expect("the program writes");

    // Act
    let choosing = run_as_agent(&debugging, &[], SELECT_SOURCE, ("name", "Build"));
    let read = for_agent(&debugging, &[], |app| StateRegistry::read(app, OUTPUT_TEXT)).unwrap_or_default();

    // Assert
    assert_eq!(choosing, CommandOutcome::Completed);
    let line_count = read.get("lines").and_then(Value::as_array).map(Vec::len);
    assert!(line_count.is_some_and(|count| count > 0), "the output of the build is empty for an agent: {read}");
    assert!(!read.to_string().contains(READ_PROGRAM_OUTPUT), "the output of the build is withheld: {read}");
}

/// Covers DEBUGRUN-082 with DEBUGRUN-078 and ADR 0006, point 5: nothing that an agent can run turns the permission on, not even with every permission that
/// there is, whether or not the user has the Options window open. The text stays withheld from an agent that has what the settings give it.
///
/// What is missing: the permission.
#[test]
fn read_program_output_when_an_agent_tries_to_turn_it_on_should_stay_off() {
    for is_options_window_open in [false, true] {
        // Arrange
        let (mut debugging, _program) = shell_with_secret().expect("the program writes");
        let _window = debugging.shell.open_window();
        if is_options_window_open {
            debugging.shell.run("tools.options");
        }
        let settings = debugging.shell.state("options.settings");
        let is_of_the_permission = |entry: &&Value| entry.to_string().contains(READ_PROGRAM_OUTPUT);
        let setting = settings.as_array().into_iter().flatten().find(is_of_the_permission).and_then(|entry| entry.get("name")?.as_str());
        let setting = setting.unwrap_or("mcp.allow-read-program-contents").to_owned();
        let every_permission: Vec<&'static str> =
            debugging.shell.context.read(CommandDispatcher::permissions).iter().map(|permission| permission.name).collect();
        let set_value = CommandArguments::default().with("setting", setting).with("value", "true");

        // Act
        run_as_agent(&debugging, &every_permission, "tools.options", ("", ""));
        let setting_it = for_agent(&debugging, &every_permission, |app| CommandDispatcher::run(CommandId::new("options.set-value"), &set_value, app));
        let enabling_all = run_as_agent(&debugging, &every_permission, "mcp.enable-all-permissions", ("", ""));
        let accepting = run_as_agent(&debugging, &every_permission, "options.accept", ("", ""));

        // Assert
        for outcome in [setting_it, enabling_all, accepting] {
            assert!(!matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. }), "an agent changed what agents may do: {outcome:?}");
        }
        let entry = permission_entry(&debugging, READ_PROGRAM_OUTPUT);
        assert_eq!(entry.get("isOn"), Some(&json!(false)), "the permission in the list: {entry}");
        let by_the_settings = debugging.shell.context.update(|app| {
            CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| StateRegistry::read(agent_app, OUTPUT_TEXT).unwrap_or_default())
        });
        assert!(!holds_a_secret(&by_the_settings.to_string()), "the text is not withheld: {by_the_settings}");
    }
}

/// Covers DEBUGRUN-082 with DEBUGRUN-026: the one line that tells how a session ended is in `debug.session` for an agent without the permission, with the
/// reason that a person reads, though the output that has the same line is withheld.
///
/// What is wrong: only that the output is not withheld.
#[test]
fn session_when_the_debugger_failed_should_tell_an_agent_the_reason_without_the_permission() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.refuse("launch", "the program is missing");
    let debugging = DebuggingShell::with_debugger(fake_adapter).expect("the shell can be set up");
    debugging.start_with(START).expect("the debugger is started");
    let has_failed = debugging.wait_for_start("notStarted");

    // Act
    let session = for_agent(&debugging, &[], |app| StateRegistry::read(app, "debug.session")).unwrap_or_default();
    let output = read_as_agent(&debugging, &[], OUTPUT_TEXT).to_string();

    // Assert
    assert!(has_failed, "the start did not fail: {}", debugging.newest_start());
    assert_eq!(session, debugging.session(), "an agent reads another end than a person");
    let reason = session.pointer("/lastEnd/reason").and_then(Value::as_str).unwrap_or_default();
    assert!(reason.contains("the program is missing"), "the state does not give the reason: {session}");
    assert!(output.contains(READ_PROGRAM_OUTPUT) && !output.contains("the program is missing"), "the output is not withheld: {output}");
}
