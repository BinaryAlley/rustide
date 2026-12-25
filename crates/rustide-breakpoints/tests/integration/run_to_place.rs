//! Behavior tests for running to a place in the source (specs/debugger/running-and-stepping.md, DEBUGRUN-120, DEBUGRUN-121 and DEBUGRUN-123).

use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use rustide_commands::{AgentAccess, CommandId, CommandOrigin, CommandOutcome, PermissionNeed};
use rustide_debug_adapter::{
    AdapterRequest,
    fixtures::{FakeDebugAdapter, FakeDebuggedProgram},
};
use rustide_user_interface::{CommandDispatcher, DebugService, PlaceStarter, RUN_PROGRAMS, RunPlace, register_place_starter};
use serde_json::{Value, json};

use crate::{
    breakpoint_session::begin,
    breakpoints_shell::{BreakpointsShell, CART},
};

/// Runs to a place.
const RUN_TO_CURSOR: &str = "editor.run-to-cursor";

/// Runs to a place whatever is on the way.
const FORCE_RUN_TO_CURSOR: &str = "editor.force-run-to-cursor";

/// How long a test waits for the fake debugger, which answers on a thread of its own. It only guards against a test hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// Lets `shell` work until `is_met` holds, and returns whether that happened in time.
pub(crate) fn wait_until(shell: &BreakpointsShell, is_met: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        shell.context.run_until_parked();
        if is_met() {
            return true;
        }
        thread::park_timeout(Duration::from_millis(5));
    }
    false
}

/// Waits until the session of `shell` is in `state`, and returns whether that happened in time.
fn wait_for_state(shell: &BreakpointsShell, state: &str) -> bool {
    wait_until(shell, || shell.state("debug.session").get("state") == Some(&json!(state)))
}

/// Begins a session in `shell` whose program is paused on line 5, and returns the debugger and the program.
pub(crate) fn paused_program(shell: &BreakpointsShell) -> Option<(FakeDebugAdapter, FakeDebuggedProgram)> {
    let fake_adapter = FakeDebugAdapter::answering();
    let source = json!({ "name": "Cart.cs", "path": shell.cart() });
    fake_adapter.set_frames(vec![json!({ "id": 1, "name": "Shop.Cart.Add()", "line": 5, "column": 9, "source": source })]);
    begin(shell, &fake_adapter).ok()?;
    let program = fake_adapter.next_program()?;
    if !wait_for_state(shell, "running") {
        return None;
    }
    program.pause("pause");
    wait_for_state(shell, "paused").then_some((fake_adapter, program))
}

/// Returns the lines of each request to set breakpoints that `program` has received.
pub(crate) fn told_lines(program: &FakeDebuggedProgram) -> Vec<Vec<u32>> {
    let lines = |request: AdapterRequest| {
        let AdapterRequest::SetBreakpoints { breakpoints, .. } = request else { return None };
        Some(breakpoints.iter().map(|breakpoint| breakpoint.line).collect())
    };
    program.requests().into_iter().filter_map(lines).collect()
}

/// Registers a stand-in for the feature that starts programs, which can start one as `can_start` says, and returns the places that it is asked to start to.
fn register_starter(shell: &BreakpointsShell, can_start: bool) -> Result<Rc<RefCell<Vec<RunPlace>>>, String> {
    let places = Rc::new(RefCell::new(Vec::new()));
    let noted = Rc::clone(&places);
    let starter = PlaceStarter {
        can_start: Rc::new(move |_| can_start),
        check: Rc::new(move |_| if can_start { Ok(()) } else { Err("There is no startup item.".to_owned()) }),
        start: Rc::new(move |place, _| {
            noted.borrow_mut().push(place);
            Ok(1)
        }),
    };
    shell.context.update(|app| register_place_starter(app, starter)).map_err(|error| error.to_string())?;
    Ok(places)
}

/// Returns why `outcome` failed, or nothing when it did not.
fn message_of(outcome: &CommandOutcome) -> &str {
    if let CommandOutcome::Failed { message } = outcome { message } else { "" }
}

/// Covers DEBUGRUN-120, DEBUGRUN-121 and DEBUGRUN-123: the commands have the labels and the shortcut of the context menu, work only in the editor by a
/// shortcut, do something, and need Run Programs from an agent.
#[test]
fn run_to_cursor_when_registered_should_take_the_place_of_the_row_that_did_nothing() {
    let cases = [(RUN_TO_CURSOR, "Run To Cursor", Some("Ctrl+F10")), (FORCE_RUN_TO_CURSOR, "Force Run To Cursor", None)];

    for (id, label, shortcut) in cases {
        // Arrange
        let shell = BreakpointsShell::new().expect("the shell can be set up");

        // Act
        let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id))).expect("the command is registered");
        let is_implemented = shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(id)));

        // Assert
        assert_eq!((command.label, command.shortcut, is_implemented), (label, shortcut, true));
        assert_eq!(command.shortcut_context, Some("Editor"), "{label}");
        assert_eq!(command.agent_access, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]), "{label}");
    }
}

/// Covers DEBUGRUN-121: on the way to the place the debugger knows the breakpoints of the user with the one command and not with the other. The list keeps
/// them.
#[test]
fn force_run_to_cursor_when_there_is_a_breakpoint_should_keep_it_from_the_debugger() {
    for (id, expected) in [(RUN_TO_CURSOR, vec![8, 7]), (FORCE_RUN_TO_CURSOR, vec![7])] {
        // Arrange
        let shell = BreakpointsShell::new().expect("the shell can be set up");
        shell.run_at("debug.toggle-breakpoint", &shell.cart(), 8);
        let (_fake_adapter, program) = paused_program(&shell).expect("the program pauses");
        let count_before = told_lines(&program).len();

        // Act
        let outcome = shell.run_at(id, &shell.cart(), 7);
        let is_told = wait_until(&shell, || told_lines(&program).len() > count_before);

        // Assert
        assert_eq!((outcome, is_told), (CommandOutcome::Completed, true), "{id}: {}", shell.status());
        assert_eq!(told_lines(&program).last(), Some(&expected), "{id}");
        assert_eq!(shell.lines(), [(8, true)], "{id}");
    }
}

/// Covers DEBUGRUN-121 and DEBUGRUN-123: without a session the startup item is started to a place that is forced, and an agent needs Run Programs and a file
/// that it may use for that.
#[test]
fn force_run_to_cursor_when_there_is_no_session_should_start_to_a_forced_place_for_those_who_may() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    let places = register_starter(&shell, true).expect("there is no other starter");
    let outside = shell.files.write("Outside/Secret.cs", CART).to_string_lossy().into_owned();
    let inside = shell.cart().to_string_lossy().into_owned();
    let given = [RUN_PROGRAMS.name];

    // Act
    let without = shell.run_as_agent(&[], FORCE_RUN_TO_CURSOR, &[("file", &inside), ("line", "7")]);
    let refused = shell.run_as_agent(&given, FORCE_RUN_TO_CURSOR, &[("file", &outside), ("line", "7")]);
    let count_before = places.borrow().len();
    let allowed = shell.run_as_agent(&given, FORCE_RUN_TO_CURSOR, &[("file", &inside), ("line", "7")]);
    let has_started = wait_until(&shell, || places.borrow().len() == 1);

    // Assert
    assert!(message_of(&without).contains(RUN_PROGRAMS.name), "{without:?}");
    assert!(message_of(&refused).contains("outside"), "{refused:?}");
    assert_eq!((count_before, allowed, has_started), (0, CommandOutcome::Completed, true));
    let started: Vec<(u32, bool)> = places.borrow().iter().map(|place| (place.start.line, place.is_forced)).collect();
    assert_eq!(started, [(7, true)]);
}

/// Covers DEBUGRUN-120: while the program is paused it goes on to the statement of the caret, or to that of the given line, or to the next one below when the
/// line has none. The state lists no breakpoint.
#[test]
fn run_to_cursor_when_the_program_is_paused_should_run_to_the_statement() {
    let cases = [("the caret", None, 8), ("line 7", Some("7"), 7), ("line 6, which is empty", Some("6"), 7)];

    for (case, line, expected) in cases {
        // Arrange
        let shell = BreakpointsShell::new().expect("the shell can be set up");
        let cart = shell.cart().to_string_lossy().into_owned();
        shell.open_cart();
        shell.put_caret("done");
        let (_fake_adapter, program) = paused_program(&shell).expect("the program pauses");

        // Act
        let is_enabled = shell.offers(RUN_TO_CURSOR).0;
        let pairs: Vec<(&str, &str)> = line.map_or_default(|line| vec![("file", cart.as_str()), ("line", line)]);
        let outcome = shell.run(RUN_TO_CURSOR, &pairs);
        let has_run = wait_until(&shell, || told_lines(&program).len() == 1 && shell.state("debug.session").get("state") == Some(&json!("running")));

        // Assert
        assert_eq!((is_enabled, outcome, has_run), (true, CommandOutcome::Completed, true), "{case}: {}", shell.status());
        assert_eq!(told_lines(&program), [[expected]], "{case}");
        assert_eq!(shell.breakpoints(), Vec::<Value>::new(), "{case}");
    }
}

/// Covers DEBUGRUN-120: without a session the startup item is started to the statement, when it can be.
#[test]
fn run_to_cursor_when_there_is_no_session_should_start_the_startup_item_to_the_place() {
    for can_start in [true, false] {
        // Arrange
        let shell = BreakpointsShell::new().expect("the shell can be set up");
        let places = register_starter(&shell, can_start).expect("there is no other starter");
        let without_a_caret = shell.offers(RUN_TO_CURSOR).0;
        shell.open_cart();
        shell.put_caret("total");

        // Act
        let is_enabled = shell.offers(RUN_TO_CURSOR).0;
        let outcome = shell.run(RUN_TO_CURSOR, &[]);

        // Assert
        assert_eq!((without_a_caret, is_enabled), (false, can_start));
        let started: Vec<(PathBuf, u32)> = places.borrow().iter().map(|place| (place.path.clone(), place.start.line)).collect();
        assert_eq!(started, if can_start { vec![(shell.cart(), 7)] } else { Vec::new() });
        assert_eq!(message_of(&outcome), if can_start { "" } else { "There is no startup item." });
    }
}

/// Covers DEBUGRUN-120: without anything that starts programs the command is not enabled and says why.
#[test]
fn run_to_cursor_when_nothing_starts_programs_should_not_be_enabled_and_fail() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    shell.open_cart();

    // Act
    let outcome = shell.run_at(RUN_TO_CURSOR, &shell.cart(), 7);

    // Assert
    assert!(!shell.offers(RUN_TO_CURSOR).0);
    assert!(message_of(&outcome).contains("stopped"), "{outcome:?}");
}

/// Covers DEBUGRUN-120: while the program runs, the command is not enabled, says so, and asks the debugger nothing.
#[test]
fn run_to_cursor_when_the_program_runs_should_fail_and_ask_nothing() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    let places = register_starter(&shell, true).expect("there is no other starter");
    shell.open_cart();
    let fake_adapter = FakeDebugAdapter::answering();
    begin(&shell, &fake_adapter).expect("the session begins");
    let is_running = wait_for_state(&shell, "running");
    let program = fake_adapter.next_program().expect("the debugger was started");

    // Act
    let is_enabled = shell.offers(RUN_TO_CURSOR).0;
    let outcome = shell.run_at(RUN_TO_CURSOR, &shell.cart(), 7);

    // Assert
    assert_eq!((is_running, is_enabled), (true, false));
    assert!(message_of(&outcome).contains("running"), "{outcome:?}");
    assert_eq!((told_lines(&program), places.borrow().len()), (Vec::new(), 0));
}

/// Covers DEBUGRUN-120: when there is no statement, or it cannot be looked for, the program stays where it is and the user is told why.
#[test]
fn run_to_cursor_when_there_is_no_statement_should_run_nothing_and_say_so() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    let notes = shell.files.write("Shop/Notes.txt", "total();\n");
    let (_fake_adapter, program) = paused_program(&shell).expect("the program pauses");
    let below_the_last = u32::try_from(CART.lines().count()).expect("the file is short");

    // Act
    let below = shell.run_at(RUN_TO_CURSOR, &shell.cart(), below_the_last);
    let status = shell.status();
    let in_notes = shell.run_at(RUN_TO_CURSOR, &notes, 1);
    let half = shell.run(RUN_TO_CURSOR, &[("line", "7")]);

    // Assert
    assert_eq!(below, CommandOutcome::Completed, "the statement is looked up in the background");
    assert!(status.contains("no statement"), "status bar: {status}");
    assert!(message_of(&in_notes).contains("where the statements") && !message_of(&in_notes).contains("breakpoint"), "{in_notes:?}");
    assert!(message_of(&half).contains("go together"), "{half:?}");
    assert_eq!((told_lines(&program), wait_for_state(&shell, "paused")), (Vec::new(), true));
}

/// Covers DEBUGRUN-120: when the session has gone on or ended while the statement was looked up, nothing is started or let run in its place.
#[test]
fn run_to_cursor_when_the_session_ends_meanwhile_should_start_nothing() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    let places = register_starter(&shell, true).expect("there is no other starter");
    let (_fake_adapter, _program) = paused_program(&shell).expect("the program pauses");
    let cart = shell.cart().to_string_lossy().into_owned();

    // Act
    let outcome = shell.start_for(CommandOrigin::User, RUN_TO_CURSOR, &[("file", &cart), ("line", "7")]);
    shell.context.update(|app| DebugService::global(app).update(app, DebugService::stop)).expect("the session can be stopped");
    shell.context.run_until_parked();

    // Assert
    assert_eq!((outcome, places.borrow().len()), (CommandOutcome::Completed, 0));
    assert!(shell.status().contains("Run To Cursor did nothing"), "status bar: {}", shell.status());
}

/// Covers DEBUGRUN-123: an agent needs Run Programs, and a file that it may use, whether or not another one exists. Refused, it moves nothing.
#[test]
fn run_to_cursor_when_an_agent_runs_it_should_need_the_permission_and_a_file_that_it_may_use() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    let outside = shell.files.write("Outside/Secret.cs", CART).to_string_lossy().into_owned();
    let missing = shell.files.path("Outside/Missing.cs").to_string_lossy().into_owned();
    let inside = shell.cart().to_string_lossy().into_owned();
    let (_fake_adapter, program) = paused_program(&shell).expect("the program pauses");
    let given = [RUN_PROGRAMS.name];

    // Act
    let without = shell.run_as_agent(&[], RUN_TO_CURSOR, &[("file", &inside), ("line", "7")]);
    let refused = [&outside, &missing].map(|file| shell.run_as_agent(&given, RUN_TO_CURSOR, &[("file", file), ("line", "7")]));
    let told_before = told_lines(&program);
    let allowed = shell.run_as_agent(&given, RUN_TO_CURSOR, &[("file", &inside), ("line", "7")]);
    let has_run = wait_until(&shell, || told_lines(&program) == [[7]]);

    // Assert
    assert!(message_of(&without).contains(RUN_PROGRAMS.name), "{without:?}");
    let [first, second] = &refused;
    assert_eq!(first, second);
    assert!(message_of(first).contains("outside") && !message_of(first).contains("Secret"), "{first:?}");
    assert_eq!((told_before, allowed, has_run), (Vec::new(), CommandOutcome::Completed, true));
}
