//! Integration tests for starting the startup item so that its program runs to a place (specs/debugger/running-and-stepping.md, DEBUGRUN-120, DEBUGRUN-121).

use rustide_commands::CommandOutcome;
use rustide_debug_adapter::{AdapterRequest, fixtures::FakeDebuggedProgram};
use rustide_host_protocol::BuildOutcome;
use rustide_text::{ByteOffset, TextChange, TextSnapshot, TextVersion};
use rustide_user_interface::{BreakpointService, NavigationService, PlaceStarter, RunPlace};
use rustide_workspace::SourcePosition;
use serde_json::json;

use crate::debugging_shell::{DebuggingShell, START};

/// The file with the place.
const FILE: &str = "Alpha/Cart.cs";

/// The line of the place when the start is asked for.
const LINE: u32 = 5;

/// Starts the startup item of `debugging` to [`LINE`], and returns the number of the start.
///
/// # Errors
///
/// Returns why nothing was started.
fn start_to_line(debugging: &DebuggingShell) -> Result<u64, String> {
    start_to(debugging, false)
}

/// Starts the startup item of `debugging` to [`LINE`], whatever is on the way when `is_forced` says so, and returns the number of the start.
///
/// # Errors
///
/// Returns why nothing was started.
fn start_to(debugging: &DebuggingShell, is_forced: bool) -> Result<u64, String> {
    let place = RunPlace { path: debugging.shell.path_of(FILE), start: SourcePosition { line: LINE, column: Some(9) }, is_forced };
    let started = debugging.shell.context.update(|app| {
        let starter = PlaceStarter::of(app).ok_or("nothing starts programs to a place")?;
        (starter.start)(place, app)
    });
    debugging.shell.context.run_until_parked();
    started
}

/// Returns whether the startup item of `debugging` can be started to a place, and why the check says that it cannot.
fn can_start(debugging: &DebuggingShell) -> (bool, String) {
    debugging
        .shell
        .context
        .read(|app| PlaceStarter::of(app).map_or_default(|starter| ((starter.can_start)(app), (starter.check)(app).err().unwrap_or_default())))
}

/// Lets the user put two empty lines at the start of the file with the place.
fn insert_two_lines(debugging: &DebuggingShell) {
    let before = TextSnapshot::new("a\nb\nc\nd\ne\n", TextVersion::default());
    let after = TextSnapshot::new("\n\na\nb\nc\nd\ne\n", TextVersion::default());
    let change = TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(0), new_end: ByteOffset::new(2) };
    let path = debugging.shell.path_of(FILE);
    debugging.shell.context.update(|app| NavigationService::report_change(app, &path, &before, &after, change));
}

/// Returns the lines of each request to set breakpoints that `program` has received.
fn told_lines(program: &FakeDebuggedProgram) -> Vec<Vec<u32>> {
    let lines = |request: AdapterRequest| {
        let AdapterRequest::SetBreakpoints { breakpoints, .. } = request else { return None };
        Some(breakpoints.iter().map(|breakpoint| breakpoint.line).collect())
    };
    program.requests().into_iter().filter_map(lines).collect()
}

/// Covers DEBUGRUN-120: the solution is built first, the place moves with the text while the build runs, and the debugger is told it before the program runs.
#[test]
fn start_to_a_place_when_the_text_is_edited_during_the_build_should_run_to_the_moved_line() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let before = can_start(&debugging);

    // Act
    let number = start_to_line(&debugging).expect("the startup item is started");
    let meanwhile = can_start(&debugging);
    let debuggers_during_build = debugging.fake_adapter.start_count();
    insert_two_lines(&debugging);
    let mut build = debugging.shell.take_started_build().expect("a build was started");
    build.send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).expect("the build is followed");
    let is_running = debugging.wait_for_session("running");
    let program = debugging.fake_adapter.next_program().expect("the debugger was started");

    // Assert
    assert_eq!((before, debuggers_during_build, is_running), ((true, String::new()), 0, true), "{:?}", debugging.newest_start());
    assert!(!meanwhile.0 && meanwhile.1.contains(&format!("Start {number}")), "{meanwhile:?}");
    assert_eq!(told_lines(&program), [[LINE + 2]]);
    let requests = program.requests();
    let told_at = requests.iter().position(|request| matches!(request, AdapterRequest::SetBreakpoints { .. }));
    let let_run_at = requests.iter().position(|request| matches!(request, AdapterRequest::ConfigurationDone));
    assert!(told_at.is_some() && told_at < let_run_at, "requests: {requests:?}");
    assert_eq!(debugging.newest_start().get("withDebugger"), Some(&json!(true)));
}

/// Covers DEBUGRUN-121: a program that is started to a place that is forced knows no breakpoint of the user before it runs.
#[test]
fn start_to_a_place_when_it_is_forced_should_keep_the_breakpoints_from_the_debugger() {
    for (is_forced, expected) in [(false, vec![LINE - 1, LINE]), (true, vec![LINE])] {
        // Arrange
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        let path = debugging.shell.path_of(FILE);
        let place = |line| SourcePosition { line, column: Some(9) };
        let breakpoints = debugging.shell.context.update(|app| BreakpointService::register(app, &debugging.shell.solution, None));
        let service = breakpoints.expect("the breakpoints are registered once");
        debugging.shell.context.update(|app| service.update(app, |set_in, context| set_in.set(&path, place(LINE - 1)..place(LINE), context)));

        // Act
        start_to(&debugging, is_forced).expect("the startup item is started");
        let mut build = debugging.shell.take_started_build().expect("a build was started");
        build.send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).expect("the build is followed");
        let is_running = debugging.wait_for_session("running");
        let program = debugging.fake_adapter.next_program().expect("the debugger was started");

        // Assert
        assert!(is_running, "{:?}", debugging.newest_start());
        assert_eq!(told_lines(&program), [expected], "is forced: {is_forced}");
    }
}

/// Covers DEBUGRUN-120: when the build fails nothing is started, and the next start does not run to the place.
#[test]
fn start_to_a_place_when_the_build_fails_should_forget_the_place() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    start_to_line(&debugging).expect("the startup item is started");
    let mut build = debugging.shell.take_started_build().expect("a build was started");

    // Act
    build.send_response(BuildOutcome::Failed, [0, 1, 0, 0]).expect("the build is followed");
    let is_given_up = debugging.wait_for_start("notStarted");
    let debugger_count = debugging.fake_adapter.start_count();
    let (_, program) = debugging.start_with(START).expect("the startup item is started");
    let is_running = debugging.wait_for_session("running");

    // Assert
    assert_eq!((is_given_up, debugger_count, is_running), (true, 0, true));
    assert_eq!(told_lines(&program), Vec::<Vec<u32>>::new());
}

/// Covers DEBUGRUN-120: during a session no other program is started to a place.
#[test]
fn start_to_a_place_when_a_program_is_debugged_should_be_refused() {
    // Arrange
    let (debugging, _program) = DebuggingShell::in_state("running").expect("the program runs");
    let before = debugging.look();

    // Act
    let asked = can_start(&debugging);
    let started = start_to_line(&debugging);

    // Assert
    assert!(!asked.0 && asked.1.contains("being debugged"), "{asked:?}");
    assert_eq!((started, debugging.look()), (Err(asked.1), before));
}

/// Covers DEBUGRUN-120, BUILD-021 and OUTSIDE-041: a start for Run To Cursor saves as every start does, so it asks before it writes over what another program
/// has written, and builds only after the answer.
#[test]
fn start_when_another_program_has_changed_a_file_should_build_only_after_the_answer() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    debugging.shell.open_document_changed_by_others("Customer.cs");

    // Act
    let started = start_to_line(&debugging);
    let is_built_unasked = debugging.shell.host.try_next_start().is_some();
    let answered = debugging.shell.answer("save-mine");
    let build = debugging.shell.take_started_build();

    // Assert
    assert_eq!((started, is_built_unasked), (Ok(1), false));
    assert_eq!((answered, debugging.shell.is_dirty()), (CommandOutcome::Completed, Some(false)));
    assert!(build.is_ok(), "nothing was built after the answer: {:?}", build.err());
}
