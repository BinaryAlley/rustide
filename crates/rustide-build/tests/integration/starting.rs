//! Behavior tests for Start Without Debugging, with builds that the test plays and programs that a test double takes (specs/build/start-toolbar.md,
//! STARTBAR-006, STARTBAR-020, STARTBAR-022, STARTBAR-023 and STARTBAR-043).

use std::{collections::BTreeMap, path::PathBuf};

use rustide_build::{BuildOptions, ProgramStart, StartedProgram};
use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_host_protocol::BuildOutcome;
use serde_json::{Value, json};

use crate::{
    build_shell::{BUILD_SOLUTION, BuildShell, CANCEL},
    fake_starter::{FakeStarter, PROCESS_ID},
    stand_in_windows::{DIAGNOSTIC_TOOLS, add_diagnostic_tools},
    startup_item::{path_text, projects},
};

/// The command that starts the startup project without the debugger.
const START_WITHOUT_DEBUGGING: &str = "debug.start-without-debugging";

/// The command of the startup item.
const SELECT_STARTUP_ITEM: &str = "debug.select-startup-item";

/// A solution with a library first, then the programs Zeta and Alpha.
const SOLUTION: &str =
    "<Solution>\n  <Project Path=\"Lib/Lib.csproj\" />\n  <Project Path=\"Zeta/Zeta.csproj\" />\n  <Project Path=\"Alpha/Alpha.csproj\" />\n</Solution>\n";

/// Sets up a shell with [`SOLUTION`] open, whose programs `starter` takes.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with(starter: &FakeStarter) -> Result<BuildShell, String> {
    BuildShell::with_programs(SOLUTION, &projects(), |options| starter.configure(options))
}

/// Sets up a shell with [`SOLUTION`] open, whose programs are started as `start` says.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_starting(start: impl Fn(&ProgramStart) -> Result<StartedProgram, String> + Send + Sync + 'static) -> Result<BuildShell, String> {
    BuildShell::with_programs(SOLUTION, &projects(), |options: BuildOptions| options.with_program_starter(start))
}

/// Returns the starts that the state `debug.starts` lists, the newest first.
fn starts(shell: &BuildShell) -> Vec<Value> {
    shell.state("debug.starts").get("starts").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the newest start.
fn newest(shell: &BuildShell) -> Value {
    starts(shell).into_iter().next().unwrap_or_default()
}

/// Returns whether a start still waits, as the state says; `None` when the state does not say.
fn is_starting(shell: &BuildShell) -> Option<bool> {
    shell.state("debug.starts").get("isStarting").and_then(Value::as_bool)
}

/// Waits until the newest start is in `state`, and returns whether it got there in time.
fn wait_for_state(shell: &BuildShell, state: &str) -> bool {
    shell.wait_until(|waiting| newest(waiting).get("state") == Some(&json!(state)))
}

/// Runs Start Without Debugging, lets its build succeed, waits until the program runs, and returns what the command returned.
///
/// # Errors
///
/// Returns what did not happen.
fn start_and_build(shell: &BuildShell) -> Result<CommandOutcome, String> {
    let outcome = shell.run(START_WITHOUT_DEBUGGING);
    let mut build = shell.take_started_build().map_err(|error| error.to_string())?;
    build.send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).map_err(|error| error.to_string())?;
    if wait_for_state(shell, "running") { Ok(outcome) } else { Err(format!("the program does not run: {}", shell.state("debug.starts"))) }
}

/// Covers STARTBAR-043: before anything was started, the state has no start.
#[test]
fn starts_when_nothing_was_started_should_be_empty() {
    // Arrange
    let shell = shell_with(&FakeStarter::new()).expect("the shell can be set up");

    // Act
    let state = shell.state("debug.starts");

    // Assert
    assert_eq!(state, json!({ "isStarting": false, "starts": [] }));
}

/// Covers STARTBAR-020 and STARTBAR-022, steps 2 and 4: the command builds the solution as Build Solution does, returns with the number of the start as
/// soon as the build has started, and starts nothing before the build has ended.
#[test]
fn start_without_debugging_when_run_should_build_the_solution_first_and_return_the_number_of_the_start() {
    // Arrange
    let starter = FakeStarter::new();
    let shell = shell_with(&starter).expect("the shell can be set up");

    // Act
    let outcome = shell.run(START_WITHOUT_DEBUGGING);
    let build = shell.take_started_build().expect("the start builds first");

    // Assert
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert_eq!(build.request.solution_path, shell.path_of("Shop.slnx").to_string_lossy());
    assert_eq!((build.request.configuration.as_deref(), build.request.platform.as_deref()), (Some("Debug"), Some("Any CPU")));
    let current = shell.current();
    assert_eq!((&current["number"], &current["kind"], &current["state"]), (&json!(1), &json!("build"), &json!("running")));
    let start = newest(&shell);
    assert_eq!((start.get("number"), start.get("state"), start.get("buildNumber")), (Some(&json!(1)), Some(&json!("building")), Some(&json!(1))));
    assert_eq!((start.get("name"), start.get("withDebugger")), (Some(&json!("Zeta")), Some(&json!(false))));
    assert_eq!(start.get("project"), Some(&path_text(&shell, "Zeta/Zeta.csproj")));
    assert_eq!((start.get("processId"), start.get("exitCode"), start.get("reason")), (None, None, None));
    assert_eq!(is_starting(&shell), Some(true));
    assert!(starter.asked().is_empty(), "nothing is started before the build has ended");
}

/// Covers DIAGTOOLS-005: a program that runs without the debugger is no debugging session, so it opens no Diagnostic Tools and nothing would collect.
#[test]
fn start_without_debugging_when_the_program_runs_should_not_open_diagnostic_tools() {
    // Arrange
    let shell = shell_with(&FakeStarter::new()).expect("the shell can be set up");
    add_diagnostic_tools(&shell).expect("the window can be added");

    // Act
    start_and_build(&shell).expect("the program runs");

    // Assert
    assert!(!shell.context.read(|app| shell.docking.read(app).layout().is_open(DIAGNOSTIC_TOOLS)));
    assert_eq!(shell.state("debug.session")["state"], "stopped");
}

/// Covers STARTBAR-022, step 3, STARTBAR-015 and STARTBAR-043: when the build has succeeded, the program of the startup project is started with its start
/// target, and the start is running with the process that was started.
#[test]
fn start_without_debugging_when_the_build_succeeds_should_start_the_program_of_the_startup_project() {
    // Arrange
    let starter = FakeStarter::new();
    let shell = shell_with(&starter).expect("the shell can be set up");

    // Act
    start_and_build(&shell).expect("the program runs");

    // Assert
    let expected = ProgramStart {
        command: "Zeta.exe".to_owned(),
        arguments: vec!["--verbose".to_owned(), "two words".to_owned()],
        working_directory: PathBuf::from("bin/Zeta"),
        environment: BTreeMap::new(),
        is_console_program: true,
    };
    assert_eq!(starter.asked(), [expected]);
    let start = newest(&shell);
    assert_eq!((start.get("state"), start.get("processId"), start.get("exitCode")), (Some(&json!("running")), Some(&json!(PROCESS_ID)), None));
    assert_eq!(is_starting(&shell), Some(false));
    assert_eq!(shell.status_bar(), "Zeta was started.");
    assert_eq!(shell.current()["state"], json!("succeeded"));
}

/// Covers STARTBAR-013 and STARTBAR-022: the project that is started is the one chosen as the startup item.
#[test]
fn start_without_debugging_when_another_startup_item_is_chosen_should_start_that_project() {
    // Arrange
    let starter = FakeStarter::new();
    let shell = shell_with(&starter).expect("the shell can be set up");
    let arguments = CommandArguments::default().with("project", shell.path_of("Alpha/Alpha.csproj").to_string_lossy());
    shell.run_with(SELECT_STARTUP_ITEM, &arguments);

    // Act
    start_and_build(&shell).expect("the program runs");

    // Assert
    assert_eq!(starter.asked().iter().map(|asked| asked.command.as_str()).collect::<Vec<_>>(), ["Alpha.exe"]);
    assert_eq!(newest(&shell).get("name"), Some(&json!("Alpha")));
}

/// Covers STARTBAR-043: a program that has ended is told with its exit code when the system tells one, and without one otherwise.
#[test]
fn starts_when_the_program_has_ended_should_tell_its_exit_code_when_it_is_known() {
    for (exit_code, expected) in [(Some(3), Some(json!(3))), (Some(0), Some(json!(0))), (None, None)] {
        // Arrange
        let starter = FakeStarter::new();
        let shell = shell_with(&starter).expect("the shell can be set up");
        start_and_build(&shell).expect("the program runs");

        // Act
        starter.end_program(exit_code).expect("the program waits for its end");

        // Assert
        assert!(wait_for_state(&shell, "ended"), "the start does not end: {}", shell.state("debug.starts"));
        let start = newest(&shell);
        assert_eq!(start.get("processId"), Some(&json!(PROCESS_ID)));
        assert_eq!(start.get("exitCode"), expected.as_ref(), "exit code {exit_code:?}");
    }
}

/// Covers STARTBAR-022, step 3, and DEBUGRUN-020: when the build fails or is cancelled, the program is not started, and the status bar and the start say
/// so.
#[test]
fn start_without_debugging_when_the_build_does_not_succeed_should_not_start_the_program() {
    for (outcome, cause) in [(BuildOutcome::Failed, "the build failed"), (BuildOutcome::Cancelled, "the build was cancelled")] {
        // Arrange
        let starter = FakeStarter::new();
        let shell = shell_with(&starter).expect("the shell can be set up");
        shell.run(START_WITHOUT_DEBUGGING);
        let mut build = shell.take_started_build().expect("the start builds first");
        if outcome == BuildOutcome::Cancelled {
            shell.run(CANCEL);
        }

        // Act
        build.send_response(outcome, [0, 1, 0, 2]).expect("the engine reads");

        // Assert
        assert!(wait_for_state(&shell, "notStarted"), "the start goes on: {}", shell.state("debug.starts"));
        let start = newest(&shell);
        let reason = start.get("reason").and_then(Value::as_str).unwrap_or_default().to_owned();
        assert!(reason.contains("Zeta") && reason.contains(cause), "reason: {reason}");
        assert_eq!((start.get("processId"), is_starting(&shell)), (None, Some(false)));
        assert_eq!(shell.status_bar(), reason);
        shell.settle();
        assert!(starter.asked().is_empty(), "a program was started after {cause}");
    }
}

/// Covers STARTBAR-022, step 3: when the build does not start, because a changed file cannot be saved, the program is not started.
#[test]
fn start_without_debugging_when_the_build_does_not_start_should_not_start_the_program() {
    // Arrange
    let starter = FakeStarter::new();
    let shell = shell_with(&starter).expect("the shell can be set up");
    let (_path, saved) = shell.open_changed_document("Customer.cs");

    // Act
    let outcome = shell.run(START_WITHOUT_DEBUGGING);
    saved.try_send(Err("the disk is full".to_owned())).expect("the document waits");

    // Assert
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert!(wait_for_state(&shell, "notStarted"), "the start goes on: {}", shell.state("debug.starts"));
    let reason = newest(&shell).get("reason").and_then(Value::as_str).unwrap_or_default().to_owned();
    assert!(reason.contains("the build did not start"), "reason: {reason}");
    assert!(shell.host.try_next_start().is_none(), "a process was started to build");
    assert_eq!(starter.asked(), Vec::<ProgramStart>::new());
}

/// Covers BUILD-021 for Start and BUILD-070: while the files are saved the build waits, and when one cannot be saved, what is said about the start names it.
#[test]
fn start_without_debugging_when_a_file_cannot_be_saved_should_name_it() {
    // Arrange
    let shell = shell_with(&FakeStarter::new()).expect("the shell can be set up");
    let (_path, saved) = shell.open_changed_document("Customer.cs");
    shell.run(START_WITHOUT_DEBUGGING);
    let while_saving = (shell.current()["state"].clone(), shell.state("build.status")["isRunning"].clone());

    // Act
    saved.try_send(Err("the disk is full".to_owned())).expect("the document waits");
    let has_ended = wait_for_state(&shell, "notStarted");

    // Assert
    assert_eq!(while_saving, (json!("waiting"), json!(true)));
    assert!(has_ended, "the start goes on: {}", shell.state("debug.starts"));
    let status = shell.status_bar();
    assert!(["Zeta", "Customer.cs", "the disk is full"].iter().all(|part| status.contains(part)), "the status bar says: {status}");
}

/// Covers STARTBAR-022, step 1, and STARTBAR-014: a startup project that builds no program is not started; nothing is built, and the command says why.
#[test]
fn start_without_debugging_when_the_startup_project_is_a_library_should_fail_and_build_nothing() {
    // Arrange
    let starter = FakeStarter::new();
    let shell = shell_with(&starter).expect("the shell can be set up");
    let arguments = CommandArguments::default().with("project", shell.path_of("Lib/Lib.csproj").to_string_lossy());
    shell.run_with(SELECT_STARTUP_ITEM, &arguments);

    // Act
    let is_enabled = shell.is_enabled(START_WITHOUT_DEBUGGING);
    let outcome = shell.run(START_WITHOUT_DEBUGGING);

    // Assert
    assert!(is_enabled, "the command stays enabled, so that it can say why the project is not started");
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("Lib") && message.contains("no program")), "{outcome:?}");
    assert_eq!(shell.state("debug.starts"), json!({ "isStarting": false, "starts": [] }));
    assert_eq!(shell.current(), Value::Null);
    assert!(shell.host.try_next_start().is_none(), "a process was started to build");
    assert_eq!(starter.asked(), Vec::<ProgramStart>::new());
}

/// Covers the edge case "The program cannot be started": the start is not started, with the reason that the system gave, and the status bar says so.
#[test]
fn start_without_debugging_when_the_program_cannot_be_started_should_tell_the_reason() {
    // Arrange
    let shell = shell_starting(|_| Err("the file is gone".to_owned())).expect("the shell can be set up");
    shell.run(START_WITHOUT_DEBUGGING);
    let mut build = shell.take_started_build().expect("the start builds first");

    // Act
    build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");

    // Assert
    assert!(wait_for_state(&shell, "notStarted"), "the start goes on: {}", shell.state("debug.starts"));
    let start = newest(&shell);
    let reason = start.get("reason").and_then(Value::as_str).unwrap_or_default().to_owned();
    assert!(reason.contains("Zeta") && reason.contains("the file is gone"), "reason: {reason}");
    assert_eq!((start.get("processId"), is_starting(&shell)), (None, Some(false)));
    assert_eq!(shell.status_bar(), reason);
}

/// Covers STARTBAR-023: a console program is started under the console host only. Without one, and with one whose file does not exist, the program is
/// not started, the start says why, and no process is started.
#[test]
fn start_without_debugging_when_there_is_no_console_host_should_not_start_a_console_program_and_tell_the_reason() {
    // Arrange
    let cases = [("no console host", None), ("a console host whose file does not exist", Some(PathBuf::from("no-such-folder").join("rustide-cli")))];

    for (case, console_host) in cases {
        let shell = BuildShell::with_programs(SOLUTION, &projects(), |options| options.with_console_host(console_host)).expect("the shell can be set up");
        shell.run(START_WITHOUT_DEBUGGING);
        let mut build = shell.take_started_build().expect("the start builds first");

        // Act
        build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");

        // Assert
        assert!(wait_for_state(&shell, "notStarted"), "{case}: the start goes on: {}", shell.state("debug.starts"));
        let start = newest(&shell);
        let reason = start.get("reason").and_then(Value::as_str).unwrap_or_default().to_owned();
        assert!(reason.contains("Zeta") && reason.contains("console"), "{case}: reason: {reason}");
        assert_eq!((start.get("processId"), is_starting(&shell)), (None, Some(false)), "{case}");
        assert_eq!(shell.status_bar(), reason, "{case}");
    }
}

/// Covers STARTBAR-006 and STARTBAR-022, step 5: while the build of a start runs, the start controls are disabled, so that there is one start at a time.
/// A program that runs without the debugger does not count as running: the controls are as at rest.
#[test]
fn start_controls_when_a_start_builds_should_be_disabled_until_the_program_runs() {
    // Arrange
    let starter = FakeStarter::new();
    let shell = shell_with(&starter).expect("the shell can be set up");
    let is_enabled_at_rest = shell.is_enabled(START_WITHOUT_DEBUGGING);
    shell.run(START_WITHOUT_DEBUGGING);
    let mut build = shell.take_started_build().expect("the start builds first");

    // Act
    let while_building = [START_WITHOUT_DEBUGGING, SELECT_STARTUP_ITEM, BUILD_SOLUTION].map(|id| shell.is_enabled(id));
    let again = shell.run(START_WITHOUT_DEBUGGING);
    build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");
    assert!(wait_for_state(&shell, "running"));

    // Assert
    assert!(is_enabled_at_rest);
    assert_eq!(while_building, [false, false, false]);
    assert_eq!(starts(&shell).len(), 1, "the disabled command starts nothing: {again:?}");
    assert_eq!([START_WITHOUT_DEBUGGING, SELECT_STARTUP_ITEM, BUILD_SOLUTION].map(|id| shell.is_enabled(id)), [true, true, true]);
}

/// Covers STARTBAR-006: while a build runs that no start asked for, Start Without Debugging is disabled and starts nothing.
#[test]
fn start_without_debugging_when_a_build_runs_should_be_disabled() {
    // Arrange
    let starter = FakeStarter::new();
    let shell = shell_with(&starter).expect("the shell can be set up");
    let mut build = shell.start_build().expect("the build starts");

    // Act
    let is_enabled = shell.is_enabled(START_WITHOUT_DEBUGGING);
    shell.run(START_WITHOUT_DEBUGGING);
    build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");

    // Assert
    assert!(!is_enabled);
    assert_eq!(shell.wait_for_end(), "succeeded");
    shell.settle();
    assert!(starts(&shell).is_empty() && starter.asked().is_empty(), "a build that no start asked for starts nothing");
}

/// Covers STARTBAR-022, step 5: closing the solution drops a start that still waits for its build.
#[test]
fn start_without_debugging_when_the_solution_is_closed_while_it_builds_should_drop_the_start() {
    // Arrange
    let starter = FakeStarter::new();
    let shell = shell_with(&starter).expect("the shell can be set up");
    shell.run(START_WITHOUT_DEBUGGING);
    let mut build = shell.take_started_build().expect("the start builds first");

    // Act
    shell.close_solution();
    let dropped = newest(&shell);
    build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");
    shell.settle();

    // Assert
    let reason = dropped.get("reason").and_then(Value::as_str).unwrap_or_default();
    assert_eq!(dropped.get("state"), Some(&json!("notStarted")));
    assert!(reason.contains("solution was closed"), "reason: {reason}");
    assert_eq!(newest(&shell).get("state"), Some(&json!("notStarted")), "the build that ended later starts nothing");
    assert_eq!(starter.asked(), Vec::<ProgramStart>::new());
    assert_eq!(is_starting(&shell), Some(false));
}

/// Covers STARTBAR-022, step 4, and STARTBAR-043: the numbers of the starts grow, and the state lists the newest first.
#[test]
fn start_without_debugging_when_run_again_should_give_the_next_number() {
    // Arrange
    let starter = FakeStarter::new();
    let shell = shell_with(&starter).expect("the shell can be set up");
    let first = start_and_build(&shell).expect("the program runs");

    // Act
    let second = start_and_build(&shell).expect("the program runs");

    // Assert
    assert_eq!((first, second), (CommandOutcome::Started { operation: 1 }, CommandOutcome::Started { operation: 2 }));
    let listed: Vec<(Value, Value)> = starts(&shell).iter().map(|start| (start["number"].clone(), start["buildNumber"].clone())).collect();
    assert_eq!(listed, [(json!(2), json!(2)), (json!(1), json!(1))]);
    assert_eq!(starter.asked().len(), 2, "the first program runs on while the second is started");
}

/// Covers STARTBAR-043: the state keeps the last 20 starts.
#[test]
fn starts_when_many_programs_were_started_should_list_the_last_twenty() {
    // Arrange
    let shell = shell_starting(|_| Ok(StartedProgram { process_id: PROCESS_ID, wait: Box::new(|| Some(0)) })).expect("the shell can be set up");

    // Act
    for number in 1..=21_u64 {
        shell.run(START_WITHOUT_DEBUGGING);
        shell.take_started_build().expect("the start builds first").send_response(BuildOutcome::Succeeded, [0; 4]).expect("the engine reads");
        let has_ended = shell.wait_until(|waiting| {
            let start = newest(waiting);
            start.get("number") == Some(&json!(number)) && start.get("state") == Some(&json!("ended"))
        });
        assert!(has_ended, "start {number} does not end: {}", shell.state("debug.starts"));
    }

    // Assert
    let numbers: Vec<Value> = starts(&shell).iter().map(|start| start["number"].clone()).collect();
    assert_eq!(numbers.len(), 20);
    assert_eq!((numbers.first(), numbers.last()), (Some(&json!(21)), Some(&json!(2))));
}

/// Covers STARTBAR-040, NOTDONE-006 and DEBUGRUN-075: the toolbar tells that Start Without Debugging works, and that Start does too.
#[test]
fn debug_toolbar_when_read_should_tell_that_start_without_debugging_is_implemented() {
    // Arrange
    let shell = shell_with(&FakeStarter::new()).expect("the shell can be set up");

    // Act
    let toolbar = shell.state("shell.toolbar");

    // Assert
    let entry_of = |command: &str| toolbar.as_array().into_iter().flatten().find(|entry| entry.get("command") == Some(&json!(command))).cloned();
    let without_debugging = entry_of(START_WITHOUT_DEBUGGING).expect("Start Without Debugging is in the toolbar");
    assert_eq!((without_debugging.get("isImplemented"), without_debugging.get("isEnabled")), (Some(&json!(true)), Some(&json!(true))));
    assert_eq!(entry_of("debug.start").and_then(|entry| entry.get("isImplemented").cloned()), Some(json!(true)));
}

/// Covers SECTX-045: a project that is given is started in place of the startup item, which stays what it was.
#[test]
fn start_without_debugging_when_a_project_is_given_should_start_it_and_keep_the_startup_item() {
    // Arrange
    let starter = FakeStarter::new();
    let shell = shell_with(&starter).expect("the shell can be set up");
    let project = shell.path_of("Alpha/Alpha.csproj").to_string_lossy().into_owned();

    // Act
    let outcome = shell.run_with(START_WITHOUT_DEBUGGING, &CommandArguments::default().with("project", project));
    let mut build = shell.take_started_build().expect("the start builds first");
    build.send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).expect("the build is listened to");
    let is_running = wait_for_state(&shell, "running");
    let given = newest(&shell);
    shell.run(START_WITHOUT_DEBUGGING);
    let next = newest(&shell);

    // Assert
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert!(is_running, "{given}");
    assert_eq!((given.get("name"), next.get("name")), (Some(&json!("Alpha")), Some(&json!("Zeta"))));
}

/// Covers SECTX-045 and STARTBAR-014: a library and a project of another solution are refused with the reason, and nothing is built.
#[test]
fn start_without_debugging_when_the_given_project_cannot_be_started_should_say_why_and_build_nothing() {
    // Arrange
    let shell = shell_with(&FakeStarter::new()).expect("the shell can be set up");

    for (project, reason) in [("Lib/Lib.csproj", "no program"), ("Other/Other.csproj", "not a project of the open solution")] {
        let path = shell.path_of(project).to_string_lossy().into_owned();

        // Act
        let outcome = shell.run_with(START_WITHOUT_DEBUGGING, &CommandArguments::default().with("project", path));

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(reason)), "case: {project}: {outcome:?}");
        assert!(starts(&shell).is_empty(), "case: {project}");
    }
}
