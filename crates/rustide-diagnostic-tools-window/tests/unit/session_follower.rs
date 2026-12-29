use std::{
    cell::Cell,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide_process_diagnostics::fixtures::{FakeMeasuredProcess, FakeRuntimeAnswer, FakeTrace, FakeTraceEvent};
use rustide_user_interface::{OutputService, fixtures::expect_other_threads};

use super::*;
use crate::{
    diagnostic_tool::{CPU_USAGE_SETTING, MEMORY_USAGE_SETTING},
    diagnostic_tools::CollectionStatus,
    event_column::EventColumn,
    graph_kind::GraphKind,
    session_event::SessionEvent,
};

/// How long a test waits for something that has to happen.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// The number of the process that the debugger names in these tests.
const PROCESS: DebuggedProgramEvent = DebuggedProgramEvent::ProcessKnown { process_id: 77 };

/// The debugger says that the program runs, without a step.
const RAN: DebuggedProgramEvent = DebuggedProgramEvent::Ran { step: None };

/// Diagnostic Tools without its window, that follows sessions of which the test tells what the debugger says, and measures a program that the test controls.
struct FollowedProgram {
    /// The application.
    context: TestAppContext,
    /// What was collected.
    tools: Entity<DiagnosticTools>,
    /// The problems that the tools reported.
    output: OutputText,
    /// The numbers of the processes that were measured.
    measured: Rc<Cell<Vec<u32>>>,
}

impl FollowedProgram {
    /// Sets it up with `start`, which begins to measure the program, and the longest time that its process may be unknown.
    ///
    /// # Errors
    ///
    /// Returns what could not be registered.
    fn new(naming_limit: Duration, start: impl Fn(&SessionClock) -> (ProcessDiagnostics, ProcessDiagnosticsEvents) + 'static) -> Result<Self, &'static str> {
        let context = TestAppContext::single();
        expect_other_threads(&context);
        let measured: Rc<Cell<Vec<u32>>> = Rc::default();
        let noted = Rc::clone(&measured);
        let (tools, output) = context.update(|app| {
            for setting in [ENABLED_SETTING, CPU_USAGE_SETTING, MEMORY_USAGE_SETTING] {
                SettingsRegistry::register(app, &setting)?;
            }
            let tools = app.new(DiagnosticTools::new);
            let output = OutputService::register(app, "Diagnostic Tools")?;
            let start: StartMeasuring = Box::new(move |process_id, clock| {
                let mut numbers = noted.take();
                numbers.push(process_id);
                noted.set(numbers);
                start(clock)
            });
            SessionFollower::follow(app, &tools, output.clone(), Measuring { start, naming_limit });
            Ok::<_, &'static str>((tools, output))
        })?;
        Ok(Self { context, tools, output, measured })
    }

    /// Sets it up with `process` as the program.
    ///
    /// # Errors
    ///
    /// Returns what could not be registered.
    fn with_process(process: &FakeMeasuredProcess) -> Result<Self, &'static str> {
        let started = process.clone();
        Self::new(NAMING_LIMIT, move |clock| started.start(clock))
    }

    /// Lets the debugger tell `events`.
    fn tell(&self, events: impl IntoIterator<Item = DebuggedProgramEvent>) {
        self.context.update(|app| {
            DebugService::global(app).update(app, |_, service_context| events.into_iter().for_each(|event| service_context.emit(event)));
        });
        self.context.run_until_parked();
    }

    /// Returns what `read` finds in what was collected.
    fn read<Output>(&self, read: impl FnOnce(&DiagnosticTools) -> Output) -> Output {
        self.context.read(|app| read(self.tools.read(app)))
    }

    /// Lets the application work until `is_met` holds for what was collected, and returns whether that happened in time.
    fn wait_until(&self, is_met: impl Fn(&DiagnosticTools) -> bool) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
        while Instant::now() < deadline {
            self.work();
            if self.read(&is_met) {
                return true;
            }
        }
        false
    }

    /// Lets the application work until `is_met` holds, as [`Self::wait_until`] does, while its timers stand still.
    fn wait_in_the_same_second(&self, is_met: impl Fn(&DiagnosticTools) -> bool) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
        while Instant::now() < deadline {
            self.context.run_until_parked();
            if self.read(&is_met) {
                return true;
            }
            thread::park_timeout(Duration::from_millis(5));
        }
        false
    }

    /// Lets the application work for a moment, in which its timers go on.
    fn work(&self) {
        thread::park_timeout(Duration::from_millis(5));
        self.context.executor().advance_clock(TICK);
        self.context.run_until_parked();
    }

    /// Returns what the tab Events says in its column Event, from the oldest event on.
    fn events(&self) -> Vec<String> {
        self.read(|tools| (0..).map_while(|number| tools.events().event(number)).map(SessionEvent::title).collect())
    }

    /// Returns the lines of the output of the tools.
    fn reported(&self) -> Vec<String> {
        let lines = self.output.snapshot();
        (0..lines.line_count()).filter_map(|index| lines.line(index)).map(|line| line.text.to_owned()).collect()
    }

    /// Gives the setting that switches the collecting on the value `is_on`.
    fn switch(&self, is_on: bool) {
        self.context.update(|app| SettingsRegistry::set(app, &ENABLED_SETTING, is_on));
        self.context.run_until_parked();
    }
}

/// Returns how many values were measured for `graph` in `tools`.
fn value_count(tools: &DiagnosticTools, graph: GraphKind) -> usize {
    tools.measurement(graph).map_or(0, |measurement| measurement.values.length())
}

/// Returns why nothing is measured for `graph` in `tools`.
fn problem(tools: &DiagnosticTools, graph: GraphKind) -> Option<String> {
    tools.measurement(graph).and_then(|measurement| measurement.problem.clone())
}

/// Covers DIAGTOOLS-004, DIAGTOOLS-041, DIAGTOOLS-045, DIAGTOOLS-140: while no window is open the memory and the use of the processor of the process that the
/// debugger names arrive; the time begins only when the program runs.
#[test]
fn follow_when_a_program_runs_should_collect_what_its_process_uses() {
    // Arrange
    let program = FollowedProgram::with_process(&FakeMeasuredProcess::default()).expect("the names are free");

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS]);
    program.work();
    let before = program.read(|tools| (tools.status(), tools.now().whole_milliseconds()));
    let measured_before = program.measured.take();
    program.tell([RAN]);

    // Assert
    assert_eq!((before, measured_before), ((CollectionStatus::Running, 0), Vec::new()));
    assert!(program.wait_until(|tools| value_count(tools, GraphKind::Memory) > 2 && value_count(tools, GraphKind::Processor) > 2));
    assert_eq!(program.measured.take(), [77]);
}

/// Covers DIAGTOOLS-015, DIAGTOOLS-140: the time goes on while the program runs, also when nothing is measured.
#[test]
fn follow_when_nothing_is_measured_should_tell_the_time_all_the_same() {
    // Arrange
    let program = FollowedProgram::with_process(&FakeMeasuredProcess::default()).expect("the names are free");

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, RAN]);

    // Assert
    assert!(program.wait_until(|tools| tools.now().whole_milliseconds() > 20));
    assert_eq!(program.measured.take(), Vec::<u32>::new());
}

/// Covers DIAGTOOLS-048, DIAGTOOLS-113, DIAGTOOLS-140: a pause lets the time stand still at once, nothing later is added while it lasts, and the program goes
/// on from there without a jump.
#[test]
fn follow_when_the_program_pauses_should_stand_still_until_it_goes_on() {
    // Arrange
    let program = FollowedProgram::with_process(&FakeMeasuredProcess::default()).expect("the names are free");
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN]);
    assert!(program.wait_until(|tools| value_count(tools, GraphKind::Memory) > 2));

    // Act
    program.tell([DebuggedProgramEvent::Paused { reason: PauseReason::Breakpoint, thread_id: Some(DebuggedThreadId::new(31)) }]);
    let at_the_pause = program.read(|tools| (tools.status(), tools.now()));
    (0..20).for_each(|_| program.work());
    let later = program.read(|tools| (tools.status(), tools.now()));
    let count_in_the_pause = program.read(|tools| value_count(tools, GraphKind::Memory));
    program.tell([DebuggedProgramEvent::Ran { step: Some(DebugStepKind::Over) }]);

    // Assert
    assert_eq!(at_the_pause.0, CollectionStatus::Paused);
    assert_eq!(later, at_the_pause);
    assert_eq!(program.events(), ["Breakpoint"]);
    assert_eq!(program.read(|tools| tools.events().event(0).map(SessionEvent::time)), Some(at_the_pause.1));
    assert!(program.wait_until(|tools| value_count(tools, GraphKind::Memory) > count_in_the_pause + 2 && tools.now() > at_the_pause.1));
}

/// Covers DIAGTOOLS-050, DIAGTOOLS-071: each reason of the debugger has its kind of event. A program that was started with a step pauses at its entry.
#[test]
fn follow_when_the_program_pauses_should_name_the_reason() {
    let cases = [
        (PauseReason::Step, "Step"),
        (PauseReason::Entry, "Step"),
        (PauseReason::Breakpoint, "Breakpoint"),
        (PauseReason::Exception, "Stop at Exception"),
        (PauseReason::Requested, "Break All"),
        (PauseReason::Unknown, "Pause"),
    ];
    for (reason, expected) in cases {
        // Arrange
        let program = FollowedProgram::with_process(&FakeMeasuredProcess::default()).expect("the names are free");

        // Act
        program.tell([DebuggedProgramEvent::SessionBegan, RAN, DebuggedProgramEvent::Paused { reason, thread_id: None }]);

        // Assert
        assert_eq!(program.events(), [expected], "{reason:?}");
    }
}

/// Covers DIAGTOOLS-043: the garbage collections that the runtime tells of are marked.
#[test]
fn follow_when_the_runtime_tells_of_garbage_collections_should_mark_them() {
    // Arrange
    let collections = [FakeTraceEvent::collection(1, 1, 0), FakeTraceEvent::collection(2, 2, 2)];
    let trace = FakeTrace::new(0, 1_000).with_collection_kind().with_events(&collections);
    let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::Sends(trace.into_answer())]);
    let program = FollowedProgram::with_process(&process).expect("the names are free");

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN]);

    // Assert
    assert!(program.wait_until(|tools| tools.collections().count() == 2));
}

/// Covers DIAGTOOLS-073, DIAGTOOLS-144: an exception is an event with its type, its message if it has one, and its thread.
#[test]
fn follow_when_the_program_throws_should_list_the_exceptions() {
    // Arrange
    let exceptions = [FakeTraceEvent::exception(1, "System.FormatException", "no number"), FakeTraceEvent::exception(2, "Shop.EmptyCartException", "")];
    let trace = FakeTrace::new(0, 1_000).with_exception_kind().with_events(&exceptions);
    let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::Sends(trace.into_answer())]);
    let program = FollowedProgram::new(NAMING_LIMIT, move |clock| process.start_for_exceptions(clock)).expect("the names are free");

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN]);

    // Assert
    assert!(program.wait_until(|tools| tools.events().count_in(None) == 2));
    assert_eq!(program.events(), ["Exception: System.FormatException: no number", "Exception: Shop.EmptyCartException"]);
    let thread = program.read(|tools| tools.events().event(0).map(|event| event.text(EventColumn::Thread)));
    assert_eq!(thread, Some(format!("[{}]", FakeTrace::THREAD_ID)));
}

/// Covers DIAGTOOLS-014, DIAGTOOLS-142: when the runtime does not tell, the graphs go on, and what is missing is said in the information and in the output.
#[test]
fn follow_when_the_runtime_refuses_should_say_what_is_missing_and_go_on() {
    // Arrange
    let refusal = b"DOTNET_IPC_V1\0\x18\0\xFF\xFF\0\0\x85\x13\x13\x80".to_vec();
    let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::SendsAndCloses(refusal)]);
    let program = FollowedProgram::with_process(&process).expect("the names are free");

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN]);

    // Assert
    assert!(program.wait_until(|tools| tools.runtime_problem().is_some()));
    let told = program.read(|tools| tools.runtime_problem().map(str::to_owned)).unwrap_or_default();
    assert!(told.starts_with("Garbage collections are not shown: ") && told.ends_with('.'), "{told}");
    assert_eq!(program.reported(), [told]);
    let count = program.read(|tools| value_count(tools, GraphKind::Memory));
    assert!(program.wait_until(|tools| value_count(tools, GraphKind::Memory) > count));
    assert_eq!(program.read(|tools| problem(tools, GraphKind::Memory)), None);
}

/// Covers DIAGTOOLS-136, DIAGTOOLS-142: garbage collections that the user does not want to see are not missed.
#[test]
fn follow_when_the_memory_is_not_wanted_should_not_miss_the_collections() {
    // Arrange
    let refusal = b"DOTNET_IPC_V1\0\x18\0\xFF\xFF\0\0\x85\x13\x13\x80".to_vec();
    let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::SendsAndCloses(refusal)]);
    let program = FollowedProgram::with_process(&process).expect("the names are free");
    program.context.update(|app| SettingsRegistry::set(app, &MEMORY_USAGE_SETTING, false));

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN]);

    // Assert
    assert!(program.wait_until(|_| !process.requests().is_empty()));
    (0..20).for_each(|_| program.work());
    assert!(program.wait_until(|tools| value_count(tools, GraphKind::Processor) > 2));
    assert_eq!(program.read(|tools| tools.runtime_problem().map(str::to_owned)), None);
    assert_eq!(program.reported(), Vec::<String>::new());
}

/// Covers DIAGTOOLS-008, DIAGTOOLS-014: a system that does not tell the numbers is named in place of both graphs and in the output.
#[test]
fn follow_when_the_system_refuses_the_numbers_should_say_so_at_both_graphs() {
    // Arrange
    let process = FakeMeasuredProcess::default();
    process.refuse_usage();
    let program = FollowedProgram::with_process(&process).expect("the names are free");

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN]);

    // Assert
    assert!(program.wait_until(|tools| problem(tools, GraphKind::Memory).is_some()));
    let told = program.read(|tools| problem(tools, GraphKind::Processor)).unwrap_or_default();
    assert!(told.starts_with("Nothing can be measured: "), "{told}");
    assert_eq!(program.reported(), [told]);
}

/// Covers DIAGTOOLS-141: a process that the debugger does not name in time is said to be missing, and when it is named after all, collecting begins.
#[test]
fn follow_when_the_debugger_names_no_process_should_say_so_until_it_does() {
    // Arrange
    let process = FakeMeasuredProcess::default();
    let program = FollowedProgram::new(Duration::ZERO, move |clock| process.start(clock)).expect("the names are free");

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, RAN]);

    // Assert
    assert!(program.wait_until(|tools| problem(tools, GraphKind::Memory).is_some()));
    let told = program.read(|tools| [GraphKind::Memory, GraphKind::Processor].map(|graph| problem(tools, graph)));
    assert_eq!(told, [Some(NO_PROCESS.to_owned()), Some(NO_PROCESS.to_owned())]);
    assert_eq!(program.reported(), [NO_PROCESS]);

    // Act
    program.tell([PROCESS]);

    // Assert
    assert!(program.wait_until(|tools| value_count(tools, GraphKind::Memory) > 1 && value_count(tools, GraphKind::Processor) > 1));
    assert_eq!(program.read(|tools| [GraphKind::Memory, GraphKind::Processor].map(|graph| problem(tools, graph))), [None, None]);
}

/// Covers DIAGTOOLS-141: a session that ends before the process was named says so, too.
#[test]
fn follow_when_the_session_ends_without_a_process_should_say_so() {
    // Arrange
    let program = FollowedProgram::with_process(&FakeMeasuredProcess::default()).expect("the names are free");

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, RAN, DebuggedProgramEvent::SessionEnded]);

    // Assert
    assert_eq!(program.read(|tools| (tools.status(), problem(tools, GraphKind::Memory))), (CollectionStatus::Ended, Some(NO_PROCESS.to_owned())));
}

/// Covers DIAGTOOLS-143: each line of both outputs is an event, one that comes in pieces is one, and what the debugger says itself is none. A line without an
/// end is listed when the program pauses, before the pause.
#[test]
fn follow_when_the_program_writes_should_list_its_lines() {
    // Arrange
    let program = FollowedProgram::with_process(&FakeMeasuredProcess::default()).expect("the names are free");
    let wrote = |category, text: &str| DebuggedProgramEvent::Wrote { category, text: text.to_owned() };

    // Act
    program.tell([
        DebuggedProgramEvent::SessionBegan,
        RAN,
        wrote(OutputCategory::StandardOutput, "3 items\r\n\r\ntot"),
        wrote(OutputCategory::StandardError, "no card\n"),
        wrote(OutputCategory::Debugger, "Loaded symbols\n"),
        wrote(OutputCategory::StandardOutput, "al 12\nName: "),
        DebuggedProgramEvent::Paused { reason: PauseReason::Requested, thread_id: None },
        RAN,
        wrote(OutputCategory::StandardOutput, "done"),
        DebuggedProgramEvent::SessionEnded,
    ]);

    // Assert
    let expected = ["Output: 3 items", "Output: no card", "Output: total 12", "Output: Name:", "Break All", "Output: done"];
    assert_eq!(program.events(), expected);
}

/// Covers DIAGTOOLS-100, DIAGTOOLS-110: the end keeps the data and ends the measuring, so that no thread and no connection is left.
#[test]
fn follow_when_the_session_ends_should_leave_nothing_running() {
    // Arrange
    let process = FakeMeasuredProcess::default();
    let program = FollowedProgram::with_process(&process).expect("the names are free");
    let users_before = process.user_count();
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN]);
    assert!(program.wait_until(|tools| value_count(tools, GraphKind::Memory) > 2));
    let users_while_running = process.user_count();

    // Act
    program.tell([DebuggedProgramEvent::SessionEnded]);
    let at_the_end = program.read(|tools| (tools.status(), tools.now(), value_count(tools, GraphKind::Memory)));

    // Assert
    assert!(users_while_running > users_before);
    assert!(program.wait_until(|_| process.user_count() == users_before), "{} users are left", process.user_count());
    assert_eq!(program.read(|tools| (tools.status(), tools.now(), value_count(tools, GraphKind::Memory))), at_the_end);
    assert_eq!(at_the_end.0, CollectionStatus::Ended);
}

/// Covers DIAGTOOLS-144, DIAGTOOLS-145, DIAGTOOLS-110: the debugger tells of the end before the runtime has told of the last exception, which is listed all the
/// same. Nothing else of the ended session changes, and a second later nobody listens any more, though the process is still there.
#[test]
fn follow_when_the_runtime_tells_after_the_end_should_still_list_it() {
    // Arrange
    let thrown = [FakeTraceEvent::exception(0, "System.FormatException", "no number")];
    let trace = FakeTrace::new(0, 1_000).with_exception_kind().with_events(&thrown);
    let (program, process) = throwing_program(FakeRuntimeAnswer::SendsAndCloses(trace.into_answer())).expect("the names are free");
    let users_before = process.user_count();

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN, DebuggedProgramEvent::SessionEnded]);
    let at_the_end = program.read(|tools| (tools.status(), tools.now(), value_count(tools, GraphKind::Memory)));
    let is_told = program.wait_in_the_same_second(|tools| tools.events().count_in(None) == 1);
    let is_listened_to = process.user_count() > users_before;

    // Assert
    assert!(is_told && is_listened_to, "{:?}", program.events());
    assert_eq!(program.events(), ["Exception: System.FormatException: no number"]);
    assert_eq!(at_the_end.0, CollectionStatus::Ended);
    assert!(program.wait_until(|_| process.user_count() == users_before), "{} users are left", process.user_count());
    assert_eq!(program.read(|tools| (tools.status(), tools.now(), value_count(tools, GraphKind::Memory))), at_the_end);
}

/// Covers DIAGTOOLS-145, DIAGTOOLS-102: with the next session the one before is no longer listened to, so nothing of it gets into the new one.
#[test]
fn follow_when_the_next_session_begins_should_no_longer_listen_to_the_one_before() {
    // Arrange
    let thrown = [FakeTraceEvent::exception(0, "System.FormatException", "no number")];
    let trace = FakeTrace::new(0, 1_000).with_exception_kind().with_events(&thrown);
    let (program, process) = throwing_program(FakeRuntimeAnswer::Sends(trace.into_answer())).expect("the names are free");
    let users_before = process.user_count();

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN, DebuggedProgramEvent::SessionEnded, DebuggedProgramEvent::SessionBegan]);

    // Assert
    assert!(program.wait_in_the_same_second(|_| process.user_count() == users_before), "{} users are left", process.user_count());
    program.context.run_until_parked();
    assert_eq!((program.read(DiagnosticTools::status), program.events()), (CollectionStatus::Running, Vec::new()));
}

/// Covers DIAGTOOLS-145, DIAGTOOLS-008: when the runtime and the system tell no more after the end, nothing is said to be missing.
#[test]
fn follow_when_the_sources_fail_after_the_end_should_report_no_problem() {
    // Arrange
    let refusal = b"DOTNET_IPC_V1\0\x18\0\xFF\xFF\0\0\x85\x13\x13\x80".to_vec();
    let (program, process) = throwing_program(FakeRuntimeAnswer::SendsAndCloses(refusal)).expect("the names are free");
    process.refuse_usage();
    let users_before = process.user_count();

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN, DebuggedProgramEvent::SessionEnded]);

    // Assert
    assert!(program.wait_in_the_same_second(|_| process.user_count() == users_before), "{} users are left", process.user_count());
    program.context.run_until_parked();
    let problems = program.read(|tools| (problem(tools, GraphKind::Memory), problem(tools, GraphKind::Processor), tools.runtime_problem().map(str::to_owned)));
    assert_eq!((problems, program.reported()), ((None, None, None), Vec::new()));
}

/// Covers DIAGTOOLS-102: a restart is a new session from 0.
#[test]
fn follow_when_the_next_session_begins_should_begin_anew() {
    // Arrange
    let program = FollowedProgram::with_process(&FakeMeasuredProcess::default()).expect("the names are free");
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN]);
    assert!(program.wait_until(|tools| value_count(tools, GraphKind::Memory) > 2));

    // Act
    program.tell([DebuggedProgramEvent::SessionEnded, DebuggedProgramEvent::SessionBegan]);
    let anew = program.read(|tools| (tools.status(), tools.now().whole_milliseconds(), value_count(tools, GraphKind::Memory)));
    program.tell([PROCESS, RAN]);

    // Assert
    assert_eq!(anew, (CollectionStatus::Running, 0, 0));
    assert!(program.wait_until(|tools| value_count(tools, GraphKind::Memory) > 2));
    assert_eq!(program.measured.take(), [77, 77]);
}

/// Covers DIAGTOOLS-006, DIAGTOOLS-146: while the option is off nothing is collected, and switching it on begins with the next session only.
#[test]
fn follow_when_switched_off_should_collect_nothing_until_the_next_session() {
    // Arrange
    let program = FollowedProgram::with_process(&FakeMeasuredProcess::default()).expect("the names are free");
    program.switch(false);
    let message = || program.read(DiagnosticTools::message).unwrap_or_default();

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN]);
    program.work();
    let while_off = message();
    program.switch(true);
    program.work();
    let after_switching = message();

    // Assert
    assert!(while_off.contains("switched off"), "{while_off}");
    assert!(after_switching.contains("next"), "{after_switching}");
    assert_eq!(program.read(DiagnosticTools::status), CollectionStatus::Skipped);
    assert_eq!(program.measured.take(), Vec::<u32>::new());

    // Act
    program.tell([DebuggedProgramEvent::SessionEnded]);
    let after_the_end = program.read(DiagnosticTools::status);
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN]);

    // Assert
    assert_eq!(after_the_end, CollectionStatus::NotStarted);
    assert!(program.wait_until(|tools| value_count(tools, GraphKind::Memory) > 2));
}

/// Covers DIAGTOOLS-146: a session that collects goes on to its end when the option is switched off; then its data is hidden while the option is off, and
/// dropped by the next session.
#[test]
fn follow_when_switched_off_during_a_session_should_collect_to_its_end() {
    // Arrange
    let program = FollowedProgram::with_process(&FakeMeasuredProcess::default()).expect("the names are free");
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN]);

    // Act
    program.switch(false);

    // Assert
    assert!(program.wait_until(|tools| value_count(tools, GraphKind::Memory) > 2 && tools.has_data()));

    // Act
    program.tell([DebuggedProgramEvent::SessionEnded]);
    let after_the_end = program.read(|tools| (tools.has_data(), tools.is_switched_off()));
    program.switch(true);
    let switched_on_again = program.read(|tools| (tools.has_data(), tools.message()));
    program.switch(false);
    program.tell([DebuggedProgramEvent::SessionBegan, DebuggedProgramEvent::SessionEnded]);
    program.switch(true);

    // Assert
    assert_eq!(after_the_end, (false, true));
    assert_eq!(switched_on_again, (true, None));
    assert!(program.read(|tools| !tools.has_data() && value_count(tools, GraphKind::Memory) == 0));
}

/// Covers DIAGTOOLS-140, DEBUGRUN-081: the newest frame tells the place, unless the debugger does not know it or the path is none that may be opened.
#[test]
fn place_of_when_given_a_frame_should_return_only_places_that_may_be_opened() {
    // Arrange
    let (local, elsewhere) =
        if cfg!(windows) { (r"C:\shop\Orders.cs", r"\\server.invalid\shop\Orders.cs") } else { ("/shop/Orders.cs", "//server.invalid/Orders.cs") };
    let program = FollowedProgram::with_process(&FakeMeasuredProcess::default()).expect("the names are free");
    let frame = |path: Option<&str>, line: u32| {
        let source = path.map(|told| serde_json::json!({ "name": "Orders.cs", "path": told }));
        serde_json::from_value::<CallFrame>(serde_json::json!({ "id": 1, "name": "Shop.Orders.Add()", "source": source, "line": line, "column": 1 }))
    };

    for (path, line, expected) in [(Some(local), 12, Some(12)), (Some(local), 0, None), (None, 12, None), (Some(elsewhere), 12, None)] {
        // Act
        let told = frame(path, line).expect("this is how a debugger writes a frame");
        let place = program.context.read(|app| place_of(&told, app));

        // Assert
        assert_eq!(place.map(|found| found.line), expected, "{path:?} {line}");
    }
}

/// The most events that are kept, and the most characters of the text of one (DIAGTOOLS-135).
const EVENT_LIMITS: (usize, usize) = (10_000, 1_000);

/// Returns a program that is followed, whose runtime does `answer` when it is asked for exceptions, with the process that stands for it.
///
/// # Errors
///
/// Returns what could not be registered.
fn throwing_program(answer: FakeRuntimeAnswer) -> Result<(FollowedProgram, FakeMeasuredProcess), &'static str> {
    let process = FakeMeasuredProcess::with_answers([answer]);
    let started = process.clone();
    Ok((FollowedProgram::new(NAMING_LIMIT, move |clock| started.start_for_exceptions(clock))?, process))
}

/// Covers DIAGTOOLS-076, DIAGTOOLS-110, DIAGTOOLS-114 and DIAGTOOLS-135: a program that throws without an end keeps no more than the limited number of events,
/// says how many were left out, is measured on, and can be paused and ended, after which nothing of it is left running.
#[test]
fn follow_when_the_program_throws_without_an_end_should_stay_limited_and_come_to_its_end() {
    // Arrange
    let thrown: Vec<FakeTraceEvent> = (0..1_000).map(|ticks| FakeTraceEvent::exception(ticks, "System.FormatException", "no number")).collect();
    let (first, again) = FakeTrace::new(0, 1_000).with_exception_kind().into_endless_answer(&thrown);
    let (program, process) = throwing_program(FakeRuntimeAnswer::SendsWithoutEnd(first, again)).expect("the names are free");
    let users_before = process.user_count();

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN]);
    let is_full = program.wait_until(|tools| tools.events().left_out() > 0);
    let count = program.read(|tools| value_count(tools, GraphKind::Memory));
    let is_measured_on = program.wait_until(|tools| value_count(tools, GraphKind::Memory) > count);
    let kept = program.read(|tools| tools.events().count_in(None));
    program.tell([DebuggedProgramEvent::Paused { reason: PauseReason::Requested, thread_id: None }]);
    let paused = program.read(DiagnosticTools::status);
    program.tell([DebuggedProgramEvent::SessionEnded]);
    let ended = program.read(DiagnosticTools::status);

    // Assert
    assert!(is_full && is_measured_on, "{kept} events are kept");
    assert!(kept <= EVENT_LIMITS.0, "{kept} events are kept");
    assert_eq!((paused, ended), (CollectionStatus::Paused, CollectionStatus::Ended));
    assert!(program.wait_until(|_| process.user_count() == users_before), "{} users are left", process.user_count());
}

/// Covers DIAGTOOLS-020, DIAGTOOLS-114 and DIAGTOOLS-145: exceptions whose times go backwards or lie beyond every limit stand in the list in the order of their
/// times, none of them after the present, and do not move the session time.
#[test]
fn follow_when_exceptions_have_impossible_times_should_keep_the_order_and_the_present() {
    // Arrange
    let ticks = [i64::MAX, 3_000, 2_000, i64::MIN, 1_000, i64::MAX, 0];
    let thrown = ticks.map(|time| FakeTraceEvent::exception(time, "System.FormatException", "no number"));
    let trace = FakeTrace::new(0, 1_000).with_exception_kind().with_events(&thrown).with_events(&thrown);
    let (program, _process) = throwing_program(FakeRuntimeAnswer::Sends(trace.into_answer())).expect("the names are free");
    let begin = Instant::now();

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN]);
    let has_come = program.wait_until(|tools| tools.events().count_in(None) == thrown.len() * 2 || tools.runtime_problem().is_some());

    // Assert
    let (times, now) = program.read(|tools| ((0..).map_while(|number| tools.events().event(number)).map(SessionEvent::time).collect::<Vec<_>>(), tools.now()));
    assert!(has_come && times.is_sorted_by(|earlier, later| earlier <= later), "{times:?}");
    assert!(times.iter().all(|time| *time <= now), "{times:?} at {now:?}");
    assert!(u128::from(now.whole_milliseconds()) <= begin.elapsed().as_millis() + 1, "{now:?}");
}

/// Covers DIAGTOOLS-135: of a type, a message and a line of output that are far too long, an event keeps no more than the limited number of characters, with at
/// most one sign for what is missing.
#[test]
fn follow_when_texts_are_very_long_should_keep_a_limited_part_of_each() {
    // Arrange
    let long = "\u{1F600}".repeat(100_000);
    let thrown = [FakeTraceEvent::exception(1, &long, "short"), FakeTraceEvent::exception(2, "short", &long), FakeTraceEvent::exception(3, &long, &long)];
    let trace = FakeTrace::new(0, 1_000).with_exception_kind().with_events(&thrown);
    let (program, _process) = throwing_program(FakeRuntimeAnswer::Sends(trace.into_answer())).expect("the names are free");
    let wrote = |text: String| DebuggedProgramEvent::Wrote { category: OutputCategory::StandardOutput, text };

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN]);
    program.tell((0..20).map(|_| wrote(long.clone())).chain([wrote("\n".to_owned())]));
    let has_come = program.wait_until(|tools| tools.events().count_in(None) == 4);

    // Assert
    let lengths: Vec<usize> = program.events().iter().map(|title| title.chars().count()).collect();
    assert!(has_come, "{lengths:?}");
    assert!(lengths.iter().all(|length| *length <= "Exception: ".len() + EVENT_LIMITS.1 + 1), "{lengths:?}");
}

/// Covers DIAGTOOLS-008, DIAGTOOLS-114 and DIAGTOOLS-142: nonsense in place of the exceptions is told in one line of the output and in the information, and
/// the output of the program, its pauses and the numbers of memory and processor go on.
#[test]
fn follow_when_the_runtime_sends_nonsense_should_say_so_once_and_go_on_with_the_session() {
    // Arrange
    let nonsense = FakeTrace::new(0, 1_000).with_object_of_size("EventBlock", i32::MAX, &[]).into_answer();
    let (program, _process) = throwing_program(FakeRuntimeAnswer::Sends(nonsense)).expect("the names are free");

    // Act
    program.tell([DebuggedProgramEvent::SessionBegan, PROCESS, RAN]);
    let is_told = program.wait_until(|tools| tools.runtime_problem().is_some());
    let count = program.read(|tools| [GraphKind::Memory, GraphKind::Processor].map(|graph| value_count(tools, graph)));
    let goes_on = program.wait_until(|tools| value_count(tools, GraphKind::Memory) > count[0] + 1 && value_count(tools, GraphKind::Processor) > count[1] + 1);
    program.tell([
        DebuggedProgramEvent::Wrote { category: OutputCategory::StandardOutput, text: "3 items\n".to_owned() },
        DebuggedProgramEvent::Paused { reason: PauseReason::Breakpoint, thread_id: None },
    ]);

    // Assert
    assert!(is_told && goes_on);
    assert_eq!(program.reported(), [program.read(|tools| tools.runtime_problem().map(str::to_owned)).unwrap_or_default()]);
    assert_eq!(program.events(), ["Output: 3 items", "Breakpoint"]);
    assert_eq!(program.read(|tools| [GraphKind::Memory, GraphKind::Processor].map(|graph| problem(tools, graph))), [None, None]);
}
