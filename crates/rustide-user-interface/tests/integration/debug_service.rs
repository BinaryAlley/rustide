//! Integration tests for [`DebugService`] with the shell's states (specs/debugger/running-and-stepping.md): the session that a feature begins, what it
//! does when it is told to, the state `debug.session` and the output "Debug".

use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::PathBuf,
    rc::Rc,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use gpui::{App, Context, Entity, Hsla, TestAppContext, VisualTestContext};
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_debug_adapter::{
    AdapterRequest, DebuggedThreadId, ExceptionBreaks, ExceptionSelection, LaunchRequest, OutputCategory, PauseReason,
    fixtures::{FakeDebugAdapter, FakeDebuggedProgram, ReceivedMessage},
};
use rustide_platform::PathDestination;
use rustide_theme::Theme;
use rustide_user_interface::{
    AgentFolders, CommandDispatcher, DebugPhase, DebugProgress, DebugService, DebugServiceError, DebugStart, DebuggedModule, DebuggedProgramEvent, FileAccess,
    FolderPlace, OutputService, StatusMessage, fixtures::expect_other_threads, to_color,
};
use rustide_workspace::{DebugStepKind, HELD_OUTPUT_PATIENCE, LateEnvironment, PausedFrames};
use serde_json::{Value, json};

use crate::file_command_shell::{FileCommandShell, UNTOUCHED};

/// How long a test waits for the fake debugger, which answers on a thread of its own. It only guards against a test hanging, also on a machine that is
/// busy with other work; no test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// The process of the program that the fake debugger starts.
const PROCESS_ID: u32 = 4242;

/// Returns the program that the sessions of these tests debug, which pauses at its first statement when `should_stop_at_entry` says so.
fn launch(should_stop_at_entry: bool) -> LaunchRequest {
    LaunchRequest {
        program: "Shop.App.dll".to_owned(),
        arguments: vec!["--verbose".to_owned()],
        working_directory: "shop".to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    }
}

/// Returns the project file of the project that the sessions of these tests start.
fn project() -> PathBuf {
    PathBuf::from("shop").join("Shop.csproj")
}

/// Lets the application of `context` work until `is_met` holds, and returns whether that happened in time.
fn wait_on(context: &TestAppContext, is_met: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        context.run_until_parked();
        if is_met() {
            return true;
        }
        thread::park_timeout(Duration::from_millis(5));
    }
    false
}

/// Returns what begins the session of the start `number` with the debugger `fake_adapter`.
pub(crate) fn start(fake_adapter: &FakeDebugAdapter, number: u64, should_stop_at_entry: bool) -> DebugStart {
    DebugStart { number, project: project(), name: "Shop".to_owned(), launch: launch(should_stop_at_entry), connect: Box::new(fake_adapter.connector()) }
}

/// The shell with the debug service and a fake debugger for its sessions.
pub(crate) struct DebuggedShell {
    /// The shell.
    pub(crate) shell: FileCommandShell,
    /// The debugger that every session of the test gets.
    pub(crate) fake_adapter: FakeDebugAdapter,
    /// The service.
    service: Entity<DebugService>,
}

impl DebuggedShell {
    /// Sets up the shell, whose sessions get `fake_adapter`.
    pub(crate) fn with_debugger(fake_adapter: FakeDebugAdapter) -> Result<Self, String> {
        let shell = FileCommandShell::new()?;
        expect_other_threads(&shell.context);
        shell.set_status(UNTOUCHED);
        let service = shell.context.update(DebugService::global);
        Ok(Self { shell, fake_adapter, service })
    }

    /// Sets up the shell with a debugger that answers by itself.
    pub(crate) fn new() -> Result<Self, String> {
        Self::with_debugger(FakeDebugAdapter::answering())
    }

    /// Runs `command` on the service and returns what it returns.
    pub(crate) fn command<Output>(&self, command: impl FnOnce(&mut DebugService, &mut Context<'_, DebugService>) -> Output) -> Output {
        self.shell.context.update(|app| self.service.update(app, command))
    }

    /// Begins the session of the start `number`.
    pub(crate) fn begin(&self, number: u64, should_stop_at_entry: bool) -> Result<(), DebugServiceError> {
        let start = start(&self.fake_adapter, number, should_stop_at_entry);
        self.command(|service, context| service.begin(start, context))
    }

    /// Begins the session of the start `number` and waits until the debugger has told the program's process; returns the program.
    ///
    /// # Errors
    ///
    /// Returns, when that did not happen, how far the session and the start have come and which requests the debugger received.
    pub(crate) fn begin_running(&self, number: u64) -> Result<FakeDebuggedProgram, String> {
        self.begin(number, false).map_err(|error| error.to_string())?;
        let is_running = self.wait_until(|waiting| waiting.session().get("state") == Some(&json!("running")) && waiting.session().get("processId").is_some());
        let state = format!("session: {}, progress: {:?}", self.session(), self.progress(number));
        let program = self.fake_adapter.next_program().ok_or_else(|| format!("the debugger was not started; {state}"))?;
        if is_running { Ok(program) } else { Err(format!("the program does not run; {state}, requests: {:?}", program.requests())) }
    }

    /// Begins the session of the start `number` and waits until its program is paused at its first statement; returns the program.
    fn begin_paused(&self, number: u64) -> Option<FakeDebuggedProgram> {
        self.begin(number, true).ok()?;
        self.wait_for_state("paused").then(|| self.fake_adapter.next_program()).flatten()
    }

    /// Lets the application work until `is_met` holds, and returns whether that happened in time.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        wait_on(&self.shell.context, || is_met(self))
    }

    /// Waits until the state `debug.session` says `state`.
    pub(crate) fn wait_for_state(&self, state: &str) -> bool {
        self.wait_until(|waiting| waiting.session().get("state") == Some(&json!(state)))
    }

    /// Returns the state `debug.session`.
    pub(crate) fn session(&self) -> Value {
        self.shell.state("debug.session")
    }

    /// Returns how far the session of the start `number` has come.
    fn progress(&self, number: u64) -> Option<DebugProgress> {
        self.shell.context.read(|app| self.service.read(app).progress_of(number))
    }

    /// Returns how far the service says that the session is.
    fn phase(&self) -> DebugPhase {
        self.shell.context.read(DebugService::phase)
    }

    /// Returns the name of the chosen output, and the text and the kind of each of its lines.
    fn output(&self) -> (Value, Vec<(String, String)>) {
        let state = self.shell.state("output.text");
        let text_of = |line: &Value, field: &str| line.get(field).and_then(Value::as_str).unwrap_or_default().to_owned();
        let lines = state.get("lines").and_then(Value::as_array).cloned().unwrap_or_default();
        (state.get("selected").cloned().unwrap_or_default(), lines.iter().map(|line| (text_of(line, "text"), text_of(line, "kind"))).collect())
    }

    /// Waits until a line of the chosen output holds `text`, and returns the kind of the first such line.
    pub(crate) fn wait_for_line(&self, text: &str) -> Option<String> {
        let find = |waiting: &Self| waiting.output().1.into_iter().find(|(line, _)| line.contains(text)).map(|(_, kind)| kind);
        self.wait_until(|waiting| find(waiting).is_some()).then(|| find(self)).flatten()
    }
}

/// Returns the text of the error that `outcome` is, or nothing when it is none.
fn refusal(outcome: Result<(), DebugServiceError>) -> String {
    outcome.err().map_or_default(|error| error.to_string())
}

/// Covers DEBUGRUN-076: without a session, and none before, the state says that the session is stopped and nothing else.
#[test]
fn state_when_no_session_was_begun_should_say_stopped_and_nothing_else() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");

    // Act
    let session = debugged.session();

    // Assert
    assert_eq!(session, json!({"state": "stopped"}));
    assert_eq!((debugged.phase(), debugged.progress(1)), (DebugPhase::Stopped, None));
    assert_eq!(debugged.fake_adapter.start_count(), 0);
}

/// Covers DEBUGRUN-020, DEBUGRUN-025 and DEBUGRUN-076: a session that begins hands the program to the debugger as it was given, chooses the output
/// "Debug", and tells its start, its project and the program's process once the debugger told it.
#[test]
fn begin_when_the_debugger_starts_the_program_should_show_a_running_session_with_its_start() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");

    // Act
    let program = debugged.begin_running(7).expect("the program runs");

    // Assert
    let expected = json!({
        "state": "running", "startNumber": 7, "project": project().to_string_lossy(), "name": "Shop", "pauseCount": 0,
        "processId": PROCESS_ID, "processName": "Shop.App.dll",
    });
    assert_eq!(debugged.session(), expected);
    assert_eq!((debugged.phase(), debugged.progress(7)), (DebugPhase::Running, Some(DebugProgress::Running { process_id: Some(PROCESS_ID) })));
    assert_eq!(debugged.output().0, json!("Debug"));
    assert!(program.requests().contains(&AdapterRequest::Launch(launch(false))), "requests: {:?}", program.requests());
}

/// The debugger of these tests answers on threads of its own. The scheduler must not take that for a mistake of the test: see [`expect_other_threads`].
#[test]
fn begin_when_the_debugger_answers_on_threads_of_its_own_should_not_be_taken_for_a_mistake_of_the_test() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");

    // Act
    let program = debugged.begin_running(1);

    // Assert
    assert!(program.is_ok(), "{program:?}");
    // This panics with the stack trace when the scheduler has looked one up.
    debugged.shell.context.dispatcher.scheduler().end_test();
}

/// Covers DEBUGRUN-001: there is one session at a time. A second one is refused before any debugger is started for it.
#[test]
fn begin_when_a_session_exists_should_refuse_and_start_no_other_debugger() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    debugged.begin_running(1).expect("the program runs");
    let before = debugged.session();

    // Act
    let second = debugged.begin(2, false);

    // Assert
    assert_eq!(second, Err(DebugServiceError::SessionExists { state: "running" }));
    assert_eq!((debugged.session(), debugged.progress(2), debugged.fake_adapter.start_count()), (before, None, 1));
}

/// Covers DEBUGRUN-026, DEBUGRUN-076 and DEBUGRUN-077, with open question 6: a debugger that cannot be started gives no session. The state stays as it
/// was, with the end of the session before; the start is told why; the user is told; and a session can begin again.
#[test]
fn begin_when_the_debugger_cannot_be_started_should_show_no_session_and_tell_why() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let first = debugged.begin_running(1).expect("the program runs");
    first.exit(0);
    assert!(debugged.wait_for_state("stopped"), "the first session goes on: {}", debugged.session());
    let before = debugged.session();
    debugged.shell.set_status(UNTOUCHED);
    debugged.fake_adapter.fail_next_start();

    // Act
    let begun = debugged.begin(2, false);
    let has_given_up = debugged.wait_until(|waiting| matches!(waiting.progress(2), Some(DebugProgress::NotStarted { .. })));

    // Assert
    assert_eq!((begun, has_given_up), (Ok(()), true), "progress: {:?}", debugged.progress(2));
    let Some(DebugProgress::NotStarted { cause }) = debugged.progress(2) else { panic!("the start has gone on: {:?}", debugged.progress(2)) };
    assert!(cause.contains("the fake debugger was told to fail this start") && !cause.ends_with('.'), "cause: {cause}");
    assert_eq!((debugged.session(), debugged.phase()), (before, DebugPhase::Stopped));
    assert!(debugged.shell.status().contains("the fake debugger was told to fail this start"), "status: {}", debugged.shell.status());
    assert_eq!(debugged.wait_for_line("the fake debugger was told to fail this start").as_deref(), Some("error"));
    assert!(debugged.begin_running(3).is_ok(), "no session can begin after the failure: {}", debugged.session());
}

/// Covers DEBUGRUN-076 with open question 6, and DEBUGRUN-026: while the debugger has not taken up the conversation there is no session yet, but none
/// can begin beside it, and it is ended with Rustide.
#[test]
fn begin_when_the_debugger_has_not_taken_up_the_conversation_should_show_no_session_yet() {
    // Arrange
    let debugged = DebuggedShell::with_debugger(FakeDebugAdapter::default()).expect("the shell can be set up");

    // Act
    let begun = debugged.begin(1, false);
    let mut process = debugged.fake_adapter.next_start().expect("the debugger was started");
    let (session, progress, phase) = (debugged.session(), debugged.progress(1), debugged.phase());
    let second = debugged.begin(2, false);
    debugged.command(DebugService::end_everything);

    // Assert
    assert_eq!((begun, session, progress), (Ok(()), json!({"state": "stopped"}), Some(DebugProgress::Starting)));
    assert_eq!(phase, DebugPhase::Stopped, "a debugger that is being started is no session yet");
    assert_eq!(second, Err(DebugServiceError::DebuggerStarting));
    assert!(process.wait_until_closed(), "the debugger runs on");
    assert!(matches!(debugged.progress(1), Some(DebugProgress::NotStarted { .. })), "progress: {:?}", debugged.progress(1));
    assert_eq!((debugged.session(), debugged.fake_adapter.start_count()), (json!({"state": "stopped"}), 1));
}

/// Covers DEBUGRUN-085: Stop Debugging gives up a start whose debugger has not answered yet. The debugger is ended, there was no session, and the next start
/// can begin.
#[test]
fn stop_when_the_debugger_has_not_taken_up_the_conversation_should_give_the_start_up() {
    // Arrange
    let debugged = DebuggedShell::with_debugger(FakeDebugAdapter::default()).expect("the shell can be set up");
    debugged.begin(1, false).expect("the start begins");
    let mut process = debugged.fake_adapter.next_start().expect("the debugger was started");

    // Act
    let stopping = debugged.command(DebugService::stop);
    let progress = debugged.progress(1);
    let next = debugged.begin(2, false);

    // Assert
    assert_eq!((stopping, next), (Ok(()), Ok(())));
    assert!(matches!(progress, Some(DebugProgress::NotStarted { .. })), "progress: {progress:?}");
    assert!(process.wait_until_closed(), "the debugger runs on");
    assert_eq!((debugged.session(), debugged.progress(2)), (json!({"state": "stopped"}), Some(DebugProgress::Starting)));
}

/// Covers DEBUGRUN-085: a debugger whose process comes only after its start was given up is ended when it comes, and nothing tells of it.
#[test]
fn stop_when_the_process_of_the_debugger_comes_later_should_end_it_then_and_change_nothing() {
    // Arrange
    let debugged = DebuggedShell::with_debugger(FakeDebugAdapter::default()).expect("the shell can be set up");
    let (let_come, held_back) = mpsc::channel::<()>();
    let connect = debugged.fake_adapter.connector();
    let connect_later = move || {
        let _was_let_come: bool = held_back.recv_timeout(WAIT_LIMIT).is_ok();
        connect()
    };
    let held_start = DebugStart { connect: Box::new(connect_later), ..start(&debugged.fake_adapter, 1, false) };
    debugged.command(|service, context| service.begin(held_start, context)).expect("the start begins");
    let look = || (debugged.progress(1), debugged.session(), debugged.output(), debugged.shell.status());

    // Act
    let stopping = debugged.command(DebugService::stop);
    let (told, started_before) = (look(), debugged.fake_adapter.start_count());
    let is_let_come = let_come.send(()).is_ok();
    let mut process = debugged.fake_adapter.next_start().expect("the process comes");
    let is_closed = process.wait_until_closed();
    debugged.shell.context.run_until_parked();

    // Assert
    assert_eq!((stopping, started_before, is_let_come), (Ok(()), 0, true));
    assert!(matches!(&told.0, Some(DebugProgress::NotStarted { cause }) if cause.contains("stopped")), "progress: {:?}", told.0);
    assert!(is_closed, "the debugger that came later runs on");
    assert_eq!(look(), told, "the debugger that came later changed something");
}

/// Covers DEBUGRUN-144: what starts the debugger can give the program variables, and without a start nothing happens.
#[test]
fn set_late_environment_when_the_debugger_is_being_started_should_reach_the_program() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    debugged.command(|service, _| service.set_late_environment(LateEnvironment::default()));
    let environment = LateEnvironment::default();
    let (filled, connect) = (LateEnvironment::clone(&environment), debugged.fake_adapter.connector());
    let variables = BTreeMap::from([("NAME".to_owned(), "value".to_owned())]);
    let late = variables.clone();
    let connect_with_variables = move || {
        let _is_first: bool = filled.set(late).is_ok();
        connect()
    };
    let begun = DebugStart { connect: Box::new(connect_with_variables), ..start(&debugged.fake_adapter, 1, false) };

    // Act
    debugged.command(|service, context| service.begin(begun, context)).expect("the start begins");
    debugged.command(|service, _| service.set_late_environment(environment));
    let is_running = wait_on(&debugged.shell.context, || matches!(debugged.progress(1), Some(DebugProgress::Running { .. })));

    // Assert
    let program = debugged.fake_adapter.next_program().expect("the debugger was started");
    let launched = program.requests().into_iter().find_map(|request| if let AdapterRequest::Launch(asked) = request { Some(asked) } else { None });
    assert_eq!((is_running, launched.map(|asked| asked.environment)), (true, Some(variables)));
}

/// Covers DEBUGRUN-145: a warning that does not need the user at once is in the output, and the status bar stays as it is.
#[test]
fn write_warning_when_called_should_leave_the_status_bar_alone() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    debugged.begin(1, false).expect("the start begins");
    let status = debugged.shell.status();

    // Act
    debugged.command(|service, _| service.write_warning("Shop runs without it.".to_owned()));

    // Assert
    assert!(debugged.output().1.iter().any(|(text, _)| text.contains("Shop runs without it.")), "{:?}", debugged.output());
    assert_eq!(debugged.shell.status(), status);
}

/// Covers DEBUGRUN-085: the first answer of a debugger whose start was given up begins no session, and the debugger is not handed the program.
#[test]
fn stop_when_the_debugger_answers_later_should_change_nothing() {
    // Arrange
    let debugged = DebuggedShell::with_debugger(FakeDebugAdapter::default()).expect("the shell can be set up");
    debugged.begin(1, false).expect("the start begins");
    let mut process = debugged.fake_adapter.next_start().expect("the debugger was started");
    let (sequence, _) = process.receive_request().expect("the debugger is asked for its first answer");
    let look = || (debugged.progress(1), debugged.session(), debugged.output(), debugged.shell.status());

    // Act
    let stopping = debugged.command(DebugService::stop);
    let told = look();
    // Whether the answer can still be written depends on how far the connection is closed by then.
    let _was_written: bool = process.respond(sequence, "initialize", &json!({})).is_ok();
    let is_closed = process.wait_until_closed();
    debugged.shell.context.run_until_parked();

    // Assert
    assert_eq!((stopping, is_closed), (Ok(()), true));
    assert_eq!(look(), told, "the late answer changed something");
    assert_eq!(told.1, json!({"state": "stopped"}), "there was no session, so none has ended");
    let is_launch = |message: &ReceivedMessage| matches!(message, ReceivedMessage::Request { request: AdapterRequest::Launch(_), .. });
    assert!(!process.received().iter().any(is_launch), "the debugger was handed the program: {:?}", process.received());
}

/// Covers DEBUGRUN-026 and EXITING-014: no debugger and no debugged program stays behind when Rustide ends.
#[test]
fn quit_when_a_debugger_was_started_should_end_it() {
    // Arrange
    let debugged = DebuggedShell::with_debugger(FakeDebugAdapter::default()).expect("the shell can be set up");
    debugged.begin(1, false).expect("the session begins");
    let mut process = debugged.fake_adapter.next_start().expect("the debugger was started");

    // Act
    debugged.shell.context.quit();

    // Assert
    assert!(process.wait_until_closed(), "the debugger runs on");
}

/// Covers DEBUGRUN-024, DEBUGRUN-030, DEBUGRUN-075 and DEBUGRUN-076: pausing, running on and each step ask the debugger for exactly that, and the state
/// follows what the debugger then says: the reason of the pause, the thread, and how often the program has paused.
#[test]
fn pause_resume_and_step_when_the_session_is_in_the_state_for_them_should_ask_the_debugger_and_follow_it() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let program = debugged.begin_running(1).expect("the program runs");
    let thread_id = DebuggedThreadId::new(1);

    // Act
    let pausing = debugged.command(DebugService::pause);
    let has_paused = debugged.wait_for_state("paused");
    let paused = debugged.session();
    let resuming = debugged.command(DebugService::resume);
    let has_run_on = debugged.wait_for_state("running");
    let running = debugged.session();

    // Assert
    assert_eq!((pausing, has_paused, resuming, has_run_on), (Ok(()), true, Ok(()), true));
    let expected_pause = json!({
        "state": "paused", "startNumber": 1, "project": project().to_string_lossy(), "name": "Shop", "pauseCount": 1,
        "processId": PROCESS_ID, "processName": "Shop.App.dll", "pauseReason": "break", "pausedThread": 1,
    });
    assert_eq!(paused, expected_pause);
    assert_eq!((running.get("pauseCount"), running.get("pauseReason"), running.get("pausedThread")), (Some(&json!(1)), None, None));
    assert_eq!(debugged.progress(1), Some(DebugProgress::Running { process_id: Some(PROCESS_ID) }));
    assert!(program.wait_for_request(|request| *request == AdapterRequest::Pause { thread_id }).is_some(), "requests: {:?}", program.requests());
    assert!(program.wait_for_request(|request| *request == AdapterRequest::Resume { thread_id }).is_some(), "requests: {:?}", program.requests());
    let steps = [
        (DebugStepKind::Into, AdapterRequest::StepInto { thread_id }),
        (DebugStepKind::Over, AdapterRequest::StepOver { thread_id }),
        (DebugStepKind::Out, AdapterRequest::StepOut { thread_id }),
    ];
    assert_eq!(debugged.command(DebugService::pause), Ok(()));
    for (count, (kind, request)) in (3_u64..).zip(steps) {
        assert!(debugged.wait_until(|waiting| waiting.session().get("pauseCount") == Some(&json!(count.saturating_sub(1)))), "{}", debugged.session());
        assert_eq!(debugged.command(|service, context| service.step(kind, context)), Ok(()), "step: {kind:?}");
        assert!(debugged.wait_until(|waiting| waiting.session().get("pauseCount") == Some(&json!(count))), "{kind:?}: {}", debugged.session());
        assert_eq!((debugged.session().get("state"), debugged.session().get("pauseReason")), (Some(&json!("paused")), Some(&json!("step"))));
        assert!(program.requests().contains(&request), "requests: {:?}", program.requests());
    }
}

/// Covers DEBUGRUN-081: a file at a pause is opened for whoever let the program run last in a session that an agent began, and for the person in one that a
/// person began, whoever stepped since. Asking for a pause lets nothing run, and without a session it is for nobody in particular.
#[test]
fn pauses_for_when_a_session_was_begun_should_name_who_let_the_program_run_last_or_the_person_whose_session_it_is() {
    let (person, agent) = (CommandOrigin::User, CommandOrigin::Agent(None));
    for (begun_for, stepped_for, expected) in [(agent, agent, agent), (agent, person, person), (person, agent, person), (person, person, person)] {
        // Arrange
        let debugged = DebuggedShell::new().expect("the shell can be set up");
        let pauses_for = || debugged.shell.context.read(|app| debugged.service.read(app).pauses_for());
        let without_session = pauses_for();
        let start = start(&debugged.fake_adapter, 1, true);
        let begun = debugged.shell.context.update(|app| {
            CommandDispatcher::run_for(app, begun_for, |origin_app| debugged.service.update(origin_app, |service, context| service.begin(start, context)))
        });
        let has_paused = debugged.wait_for_state("paused");
        let at_first = pauses_for();

        // Act
        let stepping = debugged.shell.context.update(|app| {
            let step = |origin_app: &mut App| debugged.service.update(origin_app, |service, context| service.step(DebugStepKind::Over, context));
            CommandDispatcher::run_for(app, stepped_for, step)
        });

        // Assert
        assert_eq!((begun, has_paused, stepping), (Ok(()), true, Ok(())), "{begun_for:?}, {stepped_for:?}");
        assert_eq!((without_session, at_first, pauses_for()), (CommandOrigin::Rustide, begun_for, expected), "{begun_for:?}, {stepped_for:?}");
    }
}

/// Covers DEBUGRUN-021 and DEBUGRUN-076: a program that was to pause at its first statement is paused there, which the state calls `entry`.
#[test]
fn begin_when_the_program_is_to_pause_at_its_first_statement_should_show_it_paused_at_its_entry() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");

    // Act
    let program = debugged.begin_paused(1);

    // Assert
    assert!(program.is_some(), "the program is not paused: {}", debugged.session());
    let session = debugged.session();
    assert_eq!((session.get("pauseReason"), session.get("pausedThread"), session.get("pauseCount")), (Some(&json!("entry")), Some(&json!(1)), Some(&json!(1))));
    assert_eq!(debugged.phase(), DebugPhase::Paused);
}

/// Covers DEBUGRUN-075: what a session cannot do in its state fails with the word for that state, changes nothing and asks the debugger nothing.
#[test]
fn commands_when_the_session_is_not_in_the_state_for_them_should_fail_with_the_state_and_change_nothing() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let step_into = |service: &mut DebugService, context: &mut Context<'_, DebugService>| service.step(DebugStepKind::Into, context);

    // Act
    let without_session =
        [debugged.command(DebugService::resume), debugged.command(DebugService::pause), debugged.command(step_into), debugged.command(DebugService::stop)];
    let program = debugged.begin_running(1).expect("the program runs");
    let (running_before, asked_before) = (debugged.session(), program.requests().len());
    let while_running = [debugged.command(DebugService::resume), debugged.command(step_into)];
    let (running_after, asked_after) = (debugged.session(), program.requests().len());
    assert_eq!(debugged.command(DebugService::pause), Ok(()));
    assert!(debugged.wait_for_state("paused"), "the program runs on: {}", debugged.session());
    let while_paused = refusal(debugged.command(DebugService::pause));

    // Assert
    assert!(without_session.iter().all(|outcome| *outcome == Err(DebugServiceError::NoSession)), "outcomes: {without_session:?}");
    assert!(DebugServiceError::NoSession.to_string().contains("stopped"), "the refusal does not name the state");
    for outcome in while_running {
        assert!(refusal(outcome.clone()).contains("running"), "the refusal does not name the state: {outcome:?}");
    }
    assert_eq!((running_before, asked_before), (running_after, asked_after));
    assert!(while_paused.contains("paused"), "the refusal does not name the state: {while_paused}");
}

/// Covers DEBUGRUN-022, DEBUGRUN-076 and DEBUGRUN-077: stopping ends the session at once, in whatever state it is, and says so as the last end. A program
/// that had not run by then was not started.
#[test]
fn stop_when_there_is_a_session_should_end_it_at_once_as_stopped() {
    // Arrange
    let starting_adapter = FakeDebugAdapter::answering();
    starting_adapter.leave_unanswered("configurationDone");
    let starting = DebuggedShell::with_debugger(starting_adapter).expect("the shell can be set up");
    starting.begin(1, false).expect("the session begins");
    assert!(starting.wait_for_state("starting"), "the session does not start: {}", starting.session());
    let running = DebuggedShell::new().expect("the shell can be set up");
    running.begin_running(1).expect("the program runs");
    let paused = DebuggedShell::new().expect("the shell can be set up");
    paused.begin_paused(1).expect("the program is paused");
    let ended = Some(DebugProgress::Ended { process_id: Some(PROCESS_ID), exit_code: None });

    for (debugged, expected_progress) in [(&starting, None), (&running, ended.clone()), (&paused, ended)] {
        // Act
        let stopping = debugged.command(DebugService::stop);

        // Assert
        assert_eq!(stopping, Ok(()));
        assert_eq!(debugged.session(), json!({"state": "stopped", "lastEnd": {"startNumber": 1, "how": "stopped"}}));
        let progress = debugged.progress(1);
        match expected_progress {
            Some(expected) => assert_eq!(progress, Some(expected)),
            None => assert!(matches!(&progress, Some(DebugProgress::NotStarted { cause }) if cause.contains("stopped")), "progress: {progress:?}"),
        }
        assert_eq!(debugged.begin(2, false), Ok(()), "no session can begin after the stop");
        assert!(debugged.wait_until(|waiting| waiting.session().get("startNumber") == Some(&json!(2))), "session: {}", debugged.session());
        assert_eq!(debugged.session().get("lastEnd"), None, "the end of the session before is told only while there is no session");
    }
}

/// Covers DEBUGRUN-023, DEBUGRUN-076 and DEBUGRUN-077: when the program ends by itself the session ends, and the state, the start and the output tell
/// with which exit code.
#[test]
fn session_when_the_program_ends_by_itself_should_end_as_exited_with_the_exit_code() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let program = debugged.begin_running(4).expect("the program runs");

    // Act
    program.exit(3);
    let has_ended = debugged.wait_for_state("stopped");

    // Assert
    assert!(has_ended, "the session goes on: {}", debugged.session());
    assert_eq!(debugged.session(), json!({"state": "stopped", "lastEnd": {"startNumber": 4, "how": "exited", "exitCode": 3}}));
    assert_eq!(debugged.progress(4), Some(DebugProgress::Ended { process_id: Some(PROCESS_ID), exit_code: Some(3) }));
    assert_eq!(debugged.wait_for_line("exit code 3").as_deref(), Some("buildMessage"));
    assert!(debugged.shell.status().contains("exit code 3"), "status: {}", debugged.shell.status());
}

/// Covers DEBUGRUN-026, DEBUGRUN-076 and DEBUGRUN-077: when the debugger breaks down the session ends as failed with the reason as a sentence, and the
/// user is told. A program that had not run by then was not started.
#[test]
fn session_when_the_debugger_breaks_down_should_end_as_failed_and_tell_the_user() {
    // Arrange
    let starting_adapter = FakeDebugAdapter::answering();
    starting_adapter.leave_unanswered("configurationDone");
    let starting = DebuggedShell::with_debugger(starting_adapter).expect("the shell can be set up");
    starting.begin(1, false).expect("the session begins");
    assert!(starting.wait_for_state("starting"), "the session does not start: {}", starting.session());
    let starting_program = starting.fake_adapter.next_program().expect("the debugger has a program");
    let running = DebuggedShell::new().expect("the shell can be set up");
    let running_program = running.begin_running(1).expect("the program runs");

    for (debugged, program, has_run) in [(&starting, starting_program, false), (&running, running_program, true)] {
        // Act
        program.crash();
        let has_ended = debugged.wait_for_state("stopped");

        // Assert
        assert!(has_ended, "the session goes on: {}", debugged.session());
        let session = debugged.session();
        let reason = session.pointer("/lastEnd/reason").and_then(Value::as_str).unwrap_or_default();
        assert_eq!((session.pointer("/lastEnd/how"), session.pointer("/lastEnd/startNumber")), (Some(&json!("debuggerFailed")), Some(&json!(1))));
        assert!(reason.starts_with(char::is_uppercase) && reason.ends_with('.'), "the reason is no sentence: {reason}");
        let progress = debugged.progress(1);
        if has_run {
            assert_eq!(progress, Some(DebugProgress::Ended { process_id: Some(PROCESS_ID), exit_code: None }));
        } else {
            assert!(matches!(&progress, Some(DebugProgress::NotStarted { cause }) if !cause.is_empty()), "progress: {progress:?}");
        }
        assert_eq!(debugged.wait_for_line(reason).as_deref(), Some("error"));
        assert!(debugged.shell.status().contains(reason), "status: {}", debugged.shell.status());
    }
}

/// Covers DEBUGRUN-006 and DEBUGRUN-025: the output "Debug" gets what the program writes, in the order it comes, and what the debugger reports: loaded
/// modules, ended threads and the exception that the program paused at.
#[test]
fn session_when_the_program_and_the_debugger_report_should_write_it_to_the_output_debug() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let program = debugged.begin_running(1).expect("the program runs");
    let details = json!({
        "evaluateName": "$exception", "formattedDescription": "**System.InvalidOperationException**", "fullTypeName": "System.InvalidOperationException",
        "message": "the cart is empty", "source": "Shop.App", "stackTrace": "   at Shop.App.Program.Main()", "typeName": "InvalidOperationException"
    });
    let exception =
        json!({"breakMode": "unhandled", "description": "An unhandled exception", "details": details, "exceptionId": "CLR/System.InvalidOperationException"});
    debugged.fake_adapter.set_exception(exception);
    let module = json!({"id": 7, "name": "Shop.App.dll", "path": "shop/Shop.App.dll", "symbolStatus": "Symbols loaded."});

    // Act
    program.report("module", json!({"reason": "new", "module": module}));
    program.write("stdout", "3 items\n");
    program.write("stderr", "no price for item 2\n");
    program.write("console", "the debugger's own words\n");
    program.report("thread", json!({"reason": "exited", "threadId": 9}));
    program.pause("exception");
    let exception_kind = debugged.wait_for_line("System.InvalidOperationException");

    // Assert
    assert_eq!(exception_kind.as_deref(), Some("buildMessage"), "output: {:?}", debugged.output());
    let (chosen, lines) = debugged.output();
    let position_of = |text: &str| lines.iter().position(|(line, _)| line.contains(text));
    let kind_of = |text: &str| lines.iter().find(|(line, _)| line.contains(text)).map(|(_, kind)| kind.as_str());
    let positions = ["shop/Shop.App.dll", "3 items", "no price for item 2", "the debugger's own words", "9", "the cart is empty"].map(position_of);
    assert_eq!(chosen, json!("Debug"));
    assert!(positions.iter().all(Option::is_some) && positions.is_sorted(), "the lines are not in the order they came: {lines:?}");
    assert_eq!(
        [kind_of("shop/Shop.App.dll"), kind_of("3 items"), kind_of("no price for item 2")],
        [Some("buildMessage"), Some("buildText"), Some("buildText")]
    );
    assert!(lines.iter().any(|(line, _)| line.contains("Symbols loaded.")), "the module's symbols are not told: {lines:?}");
}

/// Covers OPTDEBUG-022 and OPTDEBUG-025: whoever subscribes to the service is told each module that the program loads, whether it has symbols, and which of
/// them is the program itself.
#[test]
fn session_when_the_program_loads_modules_should_tell_the_subscribers() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let told: Rc<RefCell<Vec<DebuggedModule>>> = Rc::default();
    let receiver = Rc::clone(&told);
    let _subscription =
        debugged.shell.context.update(|app| app.subscribe(&debugged.service, move |_, module: &DebuggedModule, _| receiver.borrow_mut().push(module.clone())));
    let program = debugged.begin_running(1).expect("the program runs");
    let load = |path: &str, status: Value| {
        program.report("module", json!({"reason": "new", "module": {"id": path, "name": "a name", "path": path, "symbolStatus": status}}));
    };

    // Act
    load("shop/bin/Shop.App.dll", json!("Symbols not found."));
    load("shop/bin/Shop.Cart.dll", json!("Symbols loaded."));
    load("shop/bin/Shop.Price.dll", Value::Null);
    let were_all_told = debugged.wait_until(|_| told.borrow().len() == 3);

    // Assert
    assert!(were_all_told, "told: {told:?}");
    let module = |path: &str, has_symbols, is_program| DebuggedModule { path: PathBuf::from(path), has_symbols, is_program, project_name: "Shop".to_owned() };
    let expected = [
        module("shop/bin/Shop.App.dll", Some(false), true),
        module("shop/bin/Shop.Cart.dll", Some(true), false),
        module("shop/bin/Shop.Price.dll", None, false),
    ];
    assert_eq!(*told.borrow(), expected);
}

/// What a subscriber of the service was told of the program, in order.
type ToldEvents = Rc<RefCell<Vec<DebuggedProgramEvent>>>;

/// Subscribes to what `debugged` tells of its programs, for as long as the test runs.
fn follow_program(debugged: &DebuggedShell) -> ToldEvents {
    let told = ToldEvents::default();
    let receiver = Rc::clone(&told);
    let subscribe = |app: &mut App| app.subscribe(&debugged.service, move |_, event: &DebuggedProgramEvent, _| receiver.borrow_mut().push(event.clone()));
    debugged.shell.context.update(subscribe).detach();
    told
}

/// Covers DIAGTOOLS-140, DIAGTOOLS-141 and DIAGTOOLS-143: whoever subscribes is told in order when the session begins, which process the program is, when it
/// runs and by which step, when it pauses and why, what it writes, and the end.
#[test]
fn session_when_the_program_runs_and_pauses_should_tell_the_subscribers_each_change_in_order() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let told = follow_program(&debugged);
    let is_told = |event: &DebuggedProgramEvent| debugged.wait_until(|_| told.borrow().last() == Some(event));
    let paused = |reason| DebuggedProgramEvent::Paused { reason, thread_id: Some(DebuggedThreadId::new(1)) };
    let written = DebuggedProgramEvent::Wrote { category: OutputCategory::StandardOutput, text: "3 items\n".to_owned() };

    // Act
    let program = debugged.begin_running(1).expect("the program runs");
    program.write("stdout", "3 items\n");
    let is_text_told = is_told(&written);
    program.pause("breakpoint");
    let is_pause_told = is_told(&paused(PauseReason::Breakpoint));
    let stepping = debugged.command(|service, context| service.step(DebugStepKind::Into, context));
    let is_step_told = is_told(&paused(PauseReason::Step));
    let resuming = debugged.command(DebugService::resume);
    let is_running_told = is_told(&DebuggedProgramEvent::Ran { step: None });
    program.exit(0);
    let is_end_told = is_told(&DebuggedProgramEvent::SessionEnded);

    // Assert
    assert_eq!((stepping, resuming), (Ok(()), Ok(())));
    assert_eq!([is_text_told, is_pause_told, is_step_told, is_running_told, is_end_told], [true; 5], "told: {told:?}");
    let mut events = told.borrow().clone();
    // The debugger names the process and lets the program run in either order.
    events[1..3].sort_by_key(|event| matches!(event, DebuggedProgramEvent::Ran { .. }));
    let expected = [
        DebuggedProgramEvent::SessionBegan,
        DebuggedProgramEvent::ProcessKnown { process_id: PROCESS_ID },
        DebuggedProgramEvent::Ran { step: None },
        written,
        paused(PauseReason::Breakpoint),
        DebuggedProgramEvent::Ran { step: Some(DebugStepKind::Into) },
        paused(PauseReason::Step),
        DebuggedProgramEvent::Ran { step: None },
        DebuggedProgramEvent::SessionEnded,
    ];
    assert_eq!(events, expected);
}

/// Covers DIAGTOOLS-140: a step that the debugger refused is not the one that lets the program run later.
#[test]
fn step_when_the_debugger_refuses_should_tell_the_subscribers_nothing() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.refuse("next", "the program cannot step now");
    let debugged = DebuggedShell::with_debugger(fake_adapter).expect("the shell can be set up");
    let program = debugged.begin_paused(1);
    let told = follow_program(&debugged);

    // Act
    let stepping = debugged.command(|service, context| service.step(DebugStepKind::Over, context));
    let is_refused = debugged.wait_until(|waiting| waiting.shell.status().contains("the program cannot step now"));
    let told_at_the_refusal = told.borrow().clone();
    let resuming = debugged.command(DebugService::resume);
    let has_run_on = debugged.wait_for_state("running");

    // Assert
    assert!(program.is_some(), "session: {}", debugged.session());
    assert_eq!((stepping, is_refused, resuming, has_run_on), (Ok(()), true, Ok(()), true));
    assert_eq!(told_at_the_refusal, []);
    assert_eq!(*told.borrow(), [DebuggedProgramEvent::Ran { step: None }]);
}

/// Covers DEBUGRUN-076, DEBUGRUN-081 and DIAGTOOLS-140: a debugger that says that the program runs and then refuses the command leaves the program in the pause
/// of before. The subscribers are told so, and the pause is again for the one it was for.
#[test]
fn resume_when_the_debugger_refuses_after_it_said_that_it_runs_should_give_the_pause_back() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let agent = CommandOrigin::Agent(None);
    let start = start(&debugged.fake_adapter, 1, true);
    let begin_it = |app: &mut App| debugged.service.update(app, |service, context| service.begin(start, context));
    let begun = debugged.shell.context.update(|app| CommandDispatcher::run_for(app, agent, begin_it));
    let program = debugged.fake_adapter.next_program().expect("the debugger is started");
    assert!(debugged.wait_for_state("paused"), "session: {}", debugged.session());
    let session_before = debugged.session();
    let told = follow_program(&debugged);
    let mut process = program.take_over().expect("the debugger is there");

    // Act
    let resume = |app: &mut App| debugged.service.update(app, DebugService::resume);
    let resuming = debugged.shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::User, resume));
    let sequence = loop {
        let (sequence, request) = process.receive_request().expect("the debugger is asked to let the program run on");
        if matches!(request, AdapterRequest::Resume { .. }) {
            break sequence;
        }
    };
    process.send_event("continued", &json!({"threadId": 1, "allThreadsContinued": true})).expect("the client reads");
    let has_run = debugged.wait_for_state("running");
    let runs_for = debugged.shell.context.read(|app| debugged.service.read(app).pauses_for());
    process.refuse(sequence, "continue", "the program cannot run now").expect("the client reads");
    let is_refused = debugged.wait_until(|waiting| waiting.shell.status().contains("the program cannot run now"));

    // Assert
    assert_eq!((begun, resuming, has_run, is_refused), (Ok(()), Ok(()), true, true));
    assert_eq!(debugged.session(), session_before);
    let pauses_for = debugged.shell.context.read(|app| debugged.service.read(app).pauses_for());
    assert_eq!((runs_for, pauses_for), (CommandOrigin::User, agent));
    let paused = DebuggedProgramEvent::Paused { reason: PauseReason::Entry, thread_id: Some(DebuggedThreadId::new(1)) };
    assert_eq!(*told.borrow(), [DebuggedProgramEvent::Ran { step: None }, paused]);
}
/// Covers DIAGTOOLS-140: a program that pauses at its first statement has run before, and a stop ends the session for the subscribers, too.
#[test]
fn begin_when_the_program_pauses_at_its_entry_should_tell_the_subscribers_that_it_ran_before() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let told = follow_program(&debugged);

    // Act
    let program = debugged.begin_paused(1);
    let stopping = debugged.command(DebugService::stop);
    debugged.shell.context.run_until_parked();

    // Assert
    assert!(program.is_some(), "session: {}", debugged.session());
    assert_eq!(stopping, Ok(()));
    let events: Vec<DebuggedProgramEvent> = told.borrow().iter().filter(|event| !matches!(event, DebuggedProgramEvent::ProcessKnown { .. })).cloned().collect();
    let expected = [
        DebuggedProgramEvent::SessionBegan,
        DebuggedProgramEvent::Ran { step: None },
        DebuggedProgramEvent::Paused { reason: PauseReason::Entry, thread_id: Some(DebuggedThreadId::new(1)) },
        DebuggedProgramEvent::SessionEnded,
    ];
    assert_eq!(events, expected);
}

/// Covers DEBUGRUN-076: a debugger that cannot be started gives no session, so the subscribers hear of none.
#[test]
fn begin_when_the_debugger_cannot_be_started_should_tell_the_subscribers_nothing() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    debugged.fake_adapter.fail_next_start();
    let told = follow_program(&debugged);

    // Act
    let begun = debugged.begin(1, false);
    let has_given_up = debugged.wait_until(|waiting| matches!(waiting.progress(1), Some(DebugProgress::NotStarted { .. })));

    // Assert
    assert_eq!((begun, has_given_up), (Ok(()), true));
    assert_eq!(*told.borrow(), []);
}

/// Covers OPTDEBUG-022: a warning about the session is in the status bar and a line of its own in the output, and the session goes on.
#[test]
fn warn_when_a_program_runs_should_say_it_in_the_status_bar_and_the_output() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let _program = debugged.begin_running(1).expect("the program runs");

    // Act
    debugged.command(|service, context| service.warn("Shop has no symbols.".to_owned(), context));

    // Assert
    assert_eq!(debugged.wait_for_line("Shop has no symbols.").as_deref(), Some("warning"), "output: {:?}", debugged.output());
    assert_eq!(debugged.shell.context.read(|app| StatusMessage::text(app).to_string()), "Shop has no symbols.");
    assert_eq!(debugged.phase(), DebugPhase::Running);
}

/// Covers DEBUGRUN-075 and DEBUGRUN-076: when the debugger refuses what a command asked, the state stays as it was and the user is told.
#[test]
fn pause_when_the_debugger_refuses_should_leave_the_state_as_it_was_and_tell_the_user() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.refuse("pause", "the program cannot be paused now");
    let debugged = DebuggedShell::with_debugger(fake_adapter).expect("the shell can be set up");
    debugged.begin_running(1).expect("the program runs");
    let before = debugged.session();
    debugged.shell.set_status(UNTOUCHED);

    // Act
    let pausing = debugged.command(DebugService::pause);
    let is_told = debugged.wait_until(|waiting| waiting.shell.status().contains("the program cannot be paused now"));

    // Assert
    assert_eq!((pausing, is_told), (Ok(()), true), "status: {}", debugged.shell.status());
    assert_eq!(debugged.session(), before);
}

/// Covers DEBUGRUN-002: the title of the main window says that the program of the open solution runs, and that it is being debugged while it is
/// paused, from the beginning of the session to its end.
#[test]
fn main_window_when_a_session_runs_pauses_and_ends_should_say_so_in_its_title() {
    // Arrange
    let mut debugged = DebuggedShell::new().expect("the shell can be set up");
    let mut window = debugged.shell.open_window();
    debugged.shell.open_solution().expect("the solution opens");
    let mut titles = vec![window.window_title()];

    // Act
    let program = debugged.begin_running(1).expect("the program runs");
    titles.push(window.window_title());
    program.pause("breakpoint");
    let is_paused = debugged.wait_for_state("paused");
    titles.push(window.window_title());
    let stopping = debugged.command(DebugService::stop);
    let has_ended = debugged.wait_for_state("stopped");
    titles.push(window.window_title());

    // Assert
    assert_eq!((is_paused, stopping, has_ended), (true, Ok(()), true));
    let expected = ["Sample - Rustide", "Sample (Running) - Rustide", "Sample (Debugging) - Rustide", "Sample - Rustide"];
    assert_eq!(titles, expected.map(|title| Some(title.to_owned())));
}

/// Returns the fill with which `window` drew its status bar last: that of the quad that is as wide as the window, as high as a status bar, and ends at
/// the window's lower edge. Nothing here makes the window draw.
fn drawn_status_bar_fill(window: &mut VisualTestContext) -> Option<Hsla> {
    window.run_until_parked();
    let (quads, viewport, scale) = window.update(|drawn, _| (drawn.painted_quads(), drawn.viewport_size(), drawn.scale_factor()));
    let (width, bottom) = (f32::from(viewport.width) * scale, f32::from(viewport.height) * scale);
    let height = Theme::dark().metrics.status_bar_height.get() * scale;
    let is_near = |one: f32, other: f32| (one - other).abs() < 0.5;
    let bar = quads.iter().find(|quad| {
        let (origin, size) = (quad.bounds.origin, quad.bounds.size);
        is_near(size.width.0, width) && is_near(size.height.0, height) && is_near(origin.y.0 + size.height.0, bottom)
    });
    bar.and_then(|quad| quad.background.as_solid())
}

/// Covers DEBUGRUN-002: the main window draws its status bar again whenever the phase of the session changes, though nothing else changes at that moment:
/// in the fill of a session from the beginning of the session to its end, and in the ordinary fill before it and afterwards.
#[test]
fn main_window_when_the_phase_of_the_session_changes_should_draw_the_status_bar_in_the_fill_of_that_phase() {
    // Arrange
    let mut debugged = DebuggedShell::new().expect("the shell can be set up");
    let mut window = debugged.shell.open_window();
    let colors = Theme::dark().colors;
    let (ordinary, of_session) = (to_color(colors.status_bar_fill), to_color(colors.status_bar_debugging_fill));
    let mut fills = vec![drawn_status_bar_fill(&mut window)];

    // Act
    let program = debugged.begin_running(1).expect("the program runs");
    fills.push(drawn_status_bar_fill(&mut window));
    program.pause("breakpoint");
    let is_paused = debugged.wait_for_state("paused");
    fills.push(drawn_status_bar_fill(&mut window));
    let resuming = debugged.command(DebugService::resume);
    let has_run_on = debugged.wait_for_state("running");
    fills.push(drawn_status_bar_fill(&mut window));
    let stopping = debugged.command(DebugService::stop);
    let has_ended = debugged.wait_for_state("stopped");
    fills.push(drawn_status_bar_fill(&mut window));

    // Assert
    assert_eq!((is_paused, resuming, has_run_on, stopping, has_ended), (true, Ok(()), true, Ok(()), true));
    assert_ne!(ordinary, of_session, "the two fills can be told apart");
    assert_eq!(fills, [ordinary, of_session, of_session, of_session, ordinary].map(Some), "before, running, paused, running again, ended");
}

/// Covers the contract of the output extension point: when another feature has taken the name of the output, the service runs its sessions all the
/// same, and writes nothing into the output of that feature.
#[test]
fn global_when_the_name_of_the_output_is_taken_should_still_run_sessions() {
    // Arrange
    let context = TestAppContext::single();
    expect_other_threads(&context);
    let fake_adapter = FakeDebugAdapter::answering();
    let taken = context.update(|app| {
        app.set_global(StatusMessage::default());
        OutputService::register(app, "Debug")
    });
    let service = context.update(DebugService::global);

    // Act
    let begun = context.update(|app| service.update(app, |this, service_context| this.begin(start(&fake_adapter, 1, false), service_context)));
    let progress = || context.read(|app| service.read(app).progress_of(1));
    let is_running = wait_on(&context, || matches!(progress(), Some(DebugProgress::Running { process_id: Some(_) })));
    fake_adapter.next_program().expect("the debugger has a program").exit(0);
    let has_ended = wait_on(&context, || matches!(progress(), Some(DebugProgress::Ended { .. })));

    // Assert
    assert_eq!((begun, is_running, has_ended), (Ok(()), true, true), "progress: {:?}", progress());
    assert_eq!(taken.map(|output| output.snapshot().line_count()), Ok(0));
}

/// Returns the names of the outputs that the state `output.text` lists.
fn listed_outputs(debugged: &DebuggedShell) -> Value {
    debugged.shell.state("output.text").get("outputs").cloned().unwrap_or_default()
}

/// Covers DEBUGRUN-025: a Rustide in which nothing was debugged has no output named "Debug". The state `output.text` has nothing of one, and the name is
/// still free for whoever registers it.
#[test]
fn global_when_nothing_was_debugged_should_have_no_output_debug() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let (listed, chosen) = (listed_outputs(&debugged), debugged.output().0);

    // Act
    let registered = debugged.shell.context.update(|app| OutputService::register(app, "Debug").map(|_| ()));

    // Assert
    assert_eq!((listed, chosen), (json!([]), Value::Null));
    assert_eq!(registered, Ok(()), "the name was taken before anything was debugged");
    assert_eq!(debugged.session(), json!({"state": "stopped"}));
}

/// Covers DEBUGRUN-025: the output "Debug" comes with the first session, which chooses it, and the sessions that follow write to the same one.
#[test]
fn begin_when_it_is_the_first_session_should_bring_the_output_debug_for_all_sessions() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let listed_before = listed_outputs(&debugged);

    // Act
    let first = debugged.begin_running(1).expect("the program of the first session runs");
    let (listed, chosen) = (listed_outputs(&debugged), debugged.output().0);
    let registered = debugged.shell.context.update(|app| OutputService::register(app, "Debug").map(|_| ()));
    first.write("stdout", "the first session\n");
    first.exit(0);
    let has_ended = debugged.wait_for_state("stopped");
    let second = debugged.begin_running(2).expect("the program of the second session runs");
    second.write("stdout", "the second session\n");
    let has_written = debugged.wait_for_line("the second session").is_some();

    // Assert
    assert_eq!(listed_before, json!([]));
    assert_eq!((listed, chosen), (json!(["Debug"]), json!("Debug")));
    assert_eq!(registered, Err("Debug"), "the session has the output of this name");
    assert!(has_ended && has_written, "output: {:?}", debugged.output());
    let lines = debugged.output().1;
    let position_of = |text: &str| lines.iter().position(|(line, _)| line.contains(text));
    assert!(position_of("the first session") < position_of("the second session") && position_of("the first session").is_some(), "{lines:?}");
}

/// The pauses that an observer of the service heard of: the number of each, with the line of its newest frame.
type HeardPauses = Rc<RefCell<Vec<(u64, Option<u32>)>>>;

/// Returns a frame in line `line` of `Cart.cs`, as the protocol writes it.
fn frame_in(line: u32) -> Value {
    let source = json!({"name": "Cart.cs", "path": "shop/Cart.cs"});
    json!({"id": 10, "name": "Shop.App.Cart.Total()", "line": line, "column": 9, "endLine": line, "endColumn": 30, "moduleId": "m", "source": source})
}

/// Covers DEBUGRUN-044 and DEBUGRUN-050: while the program is paused, the service tells the frames that the debugger listed with the number of the pause,
/// and its observers hear of it when they come; while the program runs, and without a session, it tells none.
#[test]
fn paused_frames_when_the_program_pauses_should_tell_the_observers_the_frames_of_each_pause() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    debugged.fake_adapter.set_frames(vec![frame_in(22)]);
    let heard = HeardPauses::default();
    let heard_by_observer = Rc::clone(&heard);
    let _subscription = debugged.shell.context.update(|app| {
        app.observe(&debugged.service, move |service, observer_app| {
            if let Some((pause, PausedFrames::Listed { frames, .. })) = service.read(observer_app).paused_frames() {
                heard_by_observer.borrow_mut().push((pause, frames.first().map(|frame| frame.line)));
            }
        })
    });
    let is_told = || debugged.shell.context.read(|app| debugged.service.read(app).paused_frames().is_some());
    let told_without_session = is_told();

    // Act
    let program = debugged.begin_paused(1);
    let has_heard = debugged.wait_until(|_| heard.borrow().last() == Some(&(1, Some(22))));
    debugged.fake_adapter.set_frames(vec![frame_in(23)]);
    let stepping = debugged.command(|service, context| service.step(DebugStepKind::Over, context));
    let has_heard_again = debugged.wait_until(|_| heard.borrow().last() == Some(&(2, Some(23))));
    let resuming = debugged.command(DebugService::resume);
    let has_run_on = debugged.wait_for_state("running");

    // Assert
    assert!(program.is_some() && !told_without_session, "session: {}", debugged.session());
    assert_eq!((has_heard, stepping, has_heard_again), (true, Ok(()), true), "heard: {:?}", heard.borrow());
    assert_eq!((resuming, has_run_on, is_told()), (Ok(()), true, false));
}

/// Covers DEBUGRUN-117: an agent is told of a frame only when the path of its source was found to lead into a folder of the agent in this pause. A path that
/// no ordinary file has, one of an earlier pause and one of a session that has ended count as outside. Everybody else is told of all. A message in the status
/// bar about the frame goes by the same answer.
#[test]
fn check_frame_file_when_an_agent_asks_should_go_by_where_the_path_leads_in_this_pause() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let root = tempfile::tempdir().expect("a folder can be made");
    let [inside, later, outside] = ["work/Cart.cs", "work/Till.cs", "elsewhere/Vault.cs"].map(|name| root.path().join(name));
    let relative = PathBuf::from("shop/Cart.cs");
    let frame_of = |path: &PathBuf| {
        let mut frame = frame_in(22);
        frame["source"]["path"] = json!(path.to_string_lossy());
        frame
    };
    let context = &debugged.shell.context;
    let agent = CommandOrigin::Agent(Some(AgentConnectionId::new(7)));
    context.update(|app| AgentFolders::give(app, AgentConnectionId::new(7), vec![FolderPlace::new(root.path().join("work")).follow()]));
    let may_tell = |origin: CommandOrigin| {
        context.read(|app| {
            let access = FileAccess::of(app, origin);
            [&inside, &later, &outside, &relative].map(|path| debugged.service.read(app).check_frame_file(path, &access).is_ok())
        })
    };
    debugged.fake_adapter.set_frames([&inside, &outside, &relative].map(&frame_of).to_vec());
    let without_session = may_tell(agent);

    // Act
    let program = debugged.begin_paused(1);
    let is_told = debugged.wait_until(|_| may_tell(agent) == [true, false, false, false]);
    let of_others = [CommandOrigin::Agent(None), CommandOrigin::User, CommandOrigin::Rustide].map(&may_tell);
    let read_message = |path: &PathBuf| {
        context.update(|app| {
            StatusMessage::set(app, "before");
            StatusMessage::set_about_frame(app, "about the frame", Some(path));
            CommandDispatcher::run_for(app, agent, |agent_app| StatusMessage::text_for_reader(agent_app).to_string())
        })
    };
    let messages = [&inside, &outside].map(read_message);
    debugged.fake_adapter.set_frames(vec![frame_of(&later)]);
    let stepping = debugged.command(|service, service_context| service.step(DebugStepKind::Over, service_context));
    let is_told_again = debugged.wait_until(|_| may_tell(agent) == [false, true, false, false]);
    let end = debugged.command(DebugService::stop);

    // Assert
    assert!(program.is_some() && is_told, "{:?}", may_tell(agent));
    assert_eq!(without_session, [false; 4]);
    assert_eq!(of_others, [[false; 4], [true; 4], [true; 4]]);
    assert_eq!(messages, ["about the frame", "before"]);
    assert_eq!((stepping, is_told_again), (Ok(()), true), "{:?}", may_tell(agent));
    assert_eq!((end, may_tell(agent)), (Ok(()), [false; 4]));
}

/// Returns the lines of the output that hold one of `words`.
fn lines_with(debugged: &DebuggedShell, words: &[&str]) -> Vec<String> {
    debugged.output().1.into_iter().map(|(line, _)| line).filter(|line| words.iter().any(|word| line.contains(word))).collect()
}

/// Lets the debugger tell of the end of the thread `thread_id`, and returns whether that is in the output, which shows that everything before it has arrived.
/// The clock of the application stands still meanwhile.
pub(crate) fn has_arrived(debugged: &DebuggedShell, program: &FakeDebuggedProgram, thread_id: i64) -> bool {
    program.report("thread", json!({ "reason": "exited", "threadId": thread_id }));
    debugged.wait_for_line(&format!("Thread {thread_id} has ended.")).is_some()
}

/// Covers DEBUGRUN-006 (decision, 2026-12-24): a question without a line end is shown when nothing has followed it for the time of the spec, counted from the
/// last piece, and not before. The answer goes on in the same line. What the debugger reports meanwhile has a line of its own.
#[test]
fn output_when_the_program_asks_a_question_should_show_it_once_nothing_has_followed_for_a_moment() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let program = debugged.begin_running(1).expect("the program runs");
    let pass = |time: Duration| {
        debugged.shell.context.executor().advance_clock(time);
        debugged.shell.context.run_until_parked();
    };
    let nearly = HELD_OUTPUT_PATIENCE.saturating_sub(Duration::from_millis(1));
    let words = ["Your", "name", "Ada"];

    // Act
    program.write("stdout", "Your ");
    let first_has_arrived = has_arrived(&debugged, &program, 71);
    pass(nearly);
    program.write("stdout", "name? ");
    let second_has_arrived = has_arrived(&debugged, &program, 72);
    pass(nearly);
    let too_early = lines_with(&debugged, &words);
    pass(Duration::from_millis(1));
    let in_time = lines_with(&debugged, &words);
    program.write("stdout", "Ada\nHello, Ada\n");
    let answer_has_arrived = debugged.wait_for_line("Hello").is_some();

    // Assert
    assert!(first_has_arrived && second_has_arrived && answer_has_arrived, "{:?}", debugged.output());
    assert_eq!(too_early, Vec::<String>::new());
    assert_eq!(in_time, ["Your name? "]);
    assert_eq!(lines_with(&debugged, &words), ["Your name? Ada", "Hello, Ada"]);
}

/// Covers DEBUGRUN-006: only what is written in the same place goes on in a line that has not ended. An error of the program has a line of its own.
#[test]
fn output_when_the_program_writes_an_error_after_a_question_should_give_it_a_line_of_its_own() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let program = debugged.begin_running(1).expect("the program runs");
    program.write("stdout", "name? ");
    let question_has_arrived = has_arrived(&debugged, &program, 71);
    debugged.shell.context.executor().advance_clock(HELD_OUTPUT_PATIENCE);
    debugged.shell.context.run_until_parked();

    // Act
    program.write("stderr", "no name\n");
    let error_has_arrived = debugged.wait_for_line("no name").is_some();

    // Assert
    assert!(question_has_arrived && error_has_arrived, "{:?}", debugged.output());
    assert_eq!(lines_with(&debugged, &["name"]), ["name? ", "no name"]);
}

/// Returns what the fake debugger tells of an unhandled exception of the type `Shop.EmptyCartException`.
fn unhandled_exception() -> Value {
    json!({
        "breakMode": "unhandled", "description": "An unhandled exception", "exceptionId": "CLR/Shop.EmptyCartException",
        "details": {
            "evaluateName": "$exception", "formattedDescription": "**Shop.EmptyCartException**", "fullTypeName": "Shop.EmptyCartException",
            "message": "the cart is empty", "source": "Shop.App", "stackTrace": "   at Shop.App.Program.Main()", "typeName": "EmptyCartException"
        },
    })
}

/// Covers DEBUGRUN-063, DEBUGRUN-076 and AGENTS.md rule 30: when a program ends after Continue at an unhandled exception, the output says that this exception
/// ended it, with its type. A 0 is told nowhere, because the debugger says it of every such program; any other code is told beside the exception. The status
/// bar, which agents read without a permission, says nothing of what the exception was.
#[test]
fn session_when_an_unhandled_exception_ends_the_program_should_tell_the_exception_and_no_exit_code_of_zero() {
    for (told_code, expected_code) in [(0, None), (3, Some(3))] {
        // Arrange
        let debugged = DebuggedShell::new().expect("the shell can be set up");
        debugged.fake_adapter.set_exception(unhandled_exception());
        let program = debugged.begin_running(4).expect("the program runs");
        program.pause("exception");
        let is_told = debugged.wait_for_line("Exception Shop.EmptyCartException").is_some();
        let resuming = debugged.command(DebugService::resume);
        let has_run_on = debugged.wait_for_state("running");
        let line_count = debugged.output().1.len();

        // Act
        program.exit(told_code);
        let has_ended = debugged.wait_for_state("stopped");

        // Assert
        assert_eq!((is_told, resuming, has_run_on, has_ended), (true, Ok(()), true, true), "code {told_code}: {}", debugged.session());
        let mut last_end = json!({"startNumber": 4, "how": "exited"});
        if let (Some(code), Some(fields)) = (expected_code, last_end.as_object_mut()) {
            fields.insert("exitCode".to_owned(), json!(code));
        }
        assert_eq!(debugged.session(), json!({"state": "stopped", "lastEnd": last_end}));
        assert_eq!(debugged.progress(4), Some(DebugProgress::Ended { process_id: Some(PROCESS_ID), exit_code: expected_code }));
        let lines = debugged.output().1;
        let ending = lines.get(line_count..).unwrap_or_default();
        assert!(ending.iter().any(|(line, _)| line.contains("unhandled exception Shop.EmptyCartException")), "code {told_code}: {ending:?}");
        let tells_code = |text: &str| text.contains(&format!("exit code {told_code}"));
        assert_eq!(ending.iter().any(|(line, _)| tells_code(line)), expected_code.is_some(), "code {told_code}: {ending:?}");
        let status = debugged.shell.status();
        assert_eq!((status.contains("unhandled exception"), tells_code(&status)), (true, expected_code.is_some()), "status: {status}");
        assert!(!status.contains("EmptyCart"), "status: {status}");
    }
}

/// Covers DEBUGRUN-063: what an exception did to one program says nothing of the next one.
#[test]
fn session_when_the_one_before_ended_by_an_exception_should_tell_its_own_exit_code() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    debugged.fake_adapter.set_exception(unhandled_exception());
    let crashing = debugged.begin_running(1).expect("the program runs");
    crashing.pause("exception");
    let is_told = debugged.wait_for_line("Exception Shop.EmptyCartException").is_some();
    debugged.command(DebugService::resume).expect("the program is paused");
    let has_run_on = debugged.wait_for_state("running");
    crashing.exit(0);
    let has_crashed = debugged.wait_for_state("stopped");

    // Act
    let program = debugged.begin_running(2).expect("the program runs");
    program.exit(0);
    let has_ended = debugged.wait_for_state("stopped");

    // Assert
    assert!(is_told && has_run_on && has_crashed && has_ended, "session: {}", debugged.session());
    assert_eq!(debugged.session(), json!({"state": "stopped", "lastEnd": {"startNumber": 2, "how": "exited", "exitCode": 0}}));
}

/// Returns the choice that every exception of the type `type_name` pauses the program where it is thrown.
fn breaks_at(type_name: &str) -> ExceptionBreaks {
    ExceptionBreaks { thrown: ExceptionSelection::Only(vec![type_name.to_owned()]), unhandled_by_user: ExceptionSelection::None }
}

/// Returns what `program` was told about exceptions so far, in order.
fn told_exceptions(program: &FakeDebuggedProgram) -> Vec<AdapterRequest> {
    program.requests().into_iter().filter(|request| matches!(request, AdapterRequest::SetExceptionBreakpoints { .. })).collect()
}

/// Covers DEBUGRUN-065: the exceptions that a feature has told hold for every later session, a change reaches the debugger of the session at once, and the
/// same choice is not told again.
#[test]
fn set_exception_breaks_when_told_before_and_during_a_session_should_reach_the_debugger_of_every_session() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let set = |type_name: &str| debugged.command(|service, context| service.set_exception_breaks(breaks_at(type_name), context));
    let request = |type_name: &str| AdapterRequest::set_exception_breakpoints(&breaks_at(type_name));
    set("System.FormatException");

    // Act
    let first = debugged.begin_running(1).expect("the program runs");
    let at_the_start = told_exceptions(&first);
    set("System.IO.IOException");
    set("System.IO.IOException");
    let is_told = first.wait_for_request(|told| told == &request("System.IO.IOException")).is_some();
    first.exit(0);
    let has_ended = debugged.wait_for_state("stopped");
    let second = debugged.begin_running(2).expect("the program runs");

    // Assert
    assert_eq!(at_the_start, [request("System.FormatException")]);
    assert_eq!((is_told, has_ended), (true, true));
    assert_eq!(told_exceptions(&first), [request("System.FormatException"), request("System.IO.IOException")]);
    assert_eq!(told_exceptions(&second), [request("System.IO.IOException")]);
}

/// Covers DEBUGRUN-063: while no feature has told any exceptions, the debugger is told nothing about them.
#[test]
fn begin_when_no_exceptions_were_told_should_tell_the_debugger_nothing_about_them() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");

    // Act
    let program = debugged.begin_running(1).expect("the program runs");

    // Assert
    assert_eq!(told_exceptions(&program), []);
}

/// Covers DEBUGRUN-117 and DIAGTOOLS-148: whoever keeps the place of a frame is told when it was found out where its path leads, and still learns it after the
/// program has gone on. Nothing is known of another path, and nothing once the session has ended.
#[test]
fn frame_destination_when_it_was_found_out_should_be_told_to_the_observers_and_known_until_the_next_pause() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let root = tempfile::tempdir().expect("a folder can be made");
    let [file, other] = ["Cart.cs", "Till.cs"].map(|name| root.path().join(name));
    let mut frame = frame_in(22);
    frame["source"]["path"] = json!(file.to_string_lossy());
    debugged.fake_adapter.set_frames(vec![frame]);
    let context = &debugged.shell.context;
    let heard = Rc::new(RefCell::new(None));
    let (noted, observed) = (Rc::clone(&heard), file.clone());
    context.update(|app| {
        app.observe(&debugged.service, move |service, observer_app| {
            if let Some(destination) = service.read(observer_app).frame_destination(&observed) {
                *noted.borrow_mut() = Some(destination.clone());
            }
        })
        .detach();
    });
    let known = |path: &PathBuf| context.read(|app| debugged.service.read(app).frame_destination(path).cloned());

    // Act
    let program = debugged.begin_paused(1);
    let is_told = debugged.wait_until(|_| heard.borrow().is_some());
    let resuming = debugged.command(DebugService::resume);
    let has_run_on = debugged.wait_for_state("running");
    let while_running = [&file, &other].map(known);
    let end = debugged.command(DebugService::stop);

    // Assert
    assert!(program.is_some() && is_told && has_run_on, "{}", debugged.session());
    assert_eq!((resuming, end), (Ok(()), Ok(())));
    let expected = PathDestination::of(&file);
    assert_eq!((heard.borrow().as_ref(), while_running), (Some(&expected), [Some(expected.clone()), None]));
    assert_eq!(known(&file), None);
}

/// Covers DEBUGRUN-168: the threads are listed once somebody asks for them. The choice of one has its calls take the place of the others under a new number, as
/// those of another pause, while the state goes on telling the same pause.
#[test]
fn choose_thread_when_another_one_is_listed_should_tell_its_calls_as_those_of_another_pause() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    debugged.fake_adapter.set_threads(vec![json!({"id": 1, "name": "Main Thread"}), json!({"id": 2, "name": "Left Wing"})]);
    debugged.fake_adapter.set_frames(vec![frame_in(22)]);
    debugged.fake_adapter.set_frames_of_thread(2, vec![frame_in(23)]);
    let told = || {
        debugged.command(|service, _| match service.paused_frames() {
            Some((pause, PausedFrames::Listed { frames, .. })) => Some((pause, frames.first().map(|frame| frame.line))),
            Some((_, PausedFrames::Unknown | PausedFrames::Refused { .. })) | None => None,
        })
    };
    let other = DebuggedThreadId::new(2);
    let without_session = debugged.command(|service, context| service.choose_thread(other, context));

    // Act
    let program = debugged.begin_paused(1);
    let is_listed = debugged.wait_until(|_| told() == Some((1, Some(22))));
    debugged.command(DebugService::list_threads);
    let are_threads_listed = debugged.wait_until(|_| debugged.command(|service, _| service.threads().len()) == 2);
    let session = debugged.session();
    let chosen = debugged.command(|service, context| service.choose_thread(other, context));
    let is_shown = debugged.wait_until(|_| told() == Some((2, Some(23))));
    let chosen_again = debugged.command(|service, context| service.choose_thread(other, context));

    // Assert
    assert_eq!(without_session, Err(DebugServiceError::NoSession));
    assert!(program.is_some() && is_listed && are_threads_listed, "{session}");
    assert_eq!((chosen, is_shown, chosen_again), (Ok(()), true, Ok(())), "{:?}", told());
    assert_eq!((told(), debugged.session()), (Some((2, Some(23))), session));
    assert!(debugged.command(|service, _| service.is_thread_chosen()));
    assert_eq!(debugged.command(|service, _| service.paused_thread().and_then(|(_, thread)| thread)), Some(other));
}
