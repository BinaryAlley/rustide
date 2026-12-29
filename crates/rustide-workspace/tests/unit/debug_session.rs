//! Unit tests for [`DebugSession`]: what the session asks of the debugger, and in which state it is after each thing that happens
//! (specs/debugger/running-and-stepping.md).

use std::collections::{BTreeMap, VecDeque};

use rustide_debug_adapter::{
    AdapterBreakpointId, AdapterRequest, BreakpointLine, BreakpointStatus, CallFrame, CallFrameId, DebugAdapterEvent, DebuggedThreadId, DebuggedVariable,
    EvaluatedValue, ExceptionBreaks, ExceptionSelection, LaunchRequest, LeftOutEvent, MAXIMUM_MESSAGE_LENGTH, OutputCategory, PauseReason, SourceFile,
    VariableScope, VariableSetId,
    fixtures::{FakeAdapterProcess, FakeDebugAdapter, ReceivedMessage},
};
use rustide_host_protocol::{EvaluationPart, EvaluationStep};
use serde_json::{Value, json};

use crate::{
    BreakpointAction, BreakpointBinding, BreakpointId, BreakpointMessage, BreakpointSettings, DebugSession, DebugSessionEnd, DebugSessionError,
    DebugSessionEvent, DebugSessionState, DebugSessionStep, DebugStepKind, EVALUATED_MEMBER_LIMIT, ExpressionAnswer, ExpressionFailure, FinishedPlan,
    KNOWN_MODULE_LIMIT, LISTED_FRAME_LIMIT, LISTED_THREAD_LIMIT, LineBreakpoint, PausedFrames, PendingDebugAnswer, PlanAnswer, RunDestination,
    SessionBreakpoint, fixtures::plain_breakpoints,
};

/// A command of the session that lets the paused program run.
type SessionCommand = fn(&mut DebugSession) -> Result<DebugSessionStep, DebugSessionError>;

/// The thread that the program of these tests starts with.
const MAIN_THREAD: DebuggedThreadId = DebuggedThreadId::new(4348);

/// What the session says in place of the frames of a pause of which no thread is known.
const NO_THREAD_REASON: &str = "The debugger did not say which thread paused.";

/// Returns the program that the sessions of these tests debug.
fn launch() -> LaunchRequest {
    LaunchRequest {
        program: "Shop.App.dll".to_owned(),
        arguments: vec!["--verbose".to_owned()],
        working_directory: "shop".to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry: false,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    }
}

/// Returns the event of a pause of `thread_id` for `reason`.
const fn paused(reason: PauseReason, thread_id: Option<DebuggedThreadId>) -> DebugAdapterEvent {
    DebugAdapterEvent::Paused { reason, thread_id, text: None, are_all_threads_paused: true }
}

/// Returns the report that `event` was in a message that was too long.
const fn left_out(event: LeftOutEvent) -> DebugAdapterEvent {
    DebugAdapterEvent::MessageLeftOut { length: 17_000_000, event }
}

/// Returns the state of a program that paused on `thread_id` for `reason`.
const fn paused_state(reason: PauseReason, thread_id: Option<DebuggedThreadId>) -> DebugSessionState {
    DebugSessionState::Paused { reason, thread_id, text: None }
}

/// A session with the debugger that the test plays: the test reads what the session asks, answers it when it likes, and reports the debugger's events.
struct PlayedSession {
    /// The fake debugger.
    fake_adapter: FakeDebugAdapter,
    /// The debugger that the session started.
    process: FakeAdapterProcess,
    /// The session.
    session: DebugSession,
    /// The answers the session waits for, oldest first.
    pending: VecDeque<PendingDebugAnswer>,
    /// What happened in the session so far, in order.
    events: Vec<DebugSessionEvent>,
    /// The plans that ended so far, in order.
    finished_plans: Vec<FinishedPlan>,
}

impl PlayedSession {
    /// Starts a session, and returns it with its first step taken; `None` when the session started no debugger.
    fn start() -> Option<Self> {
        let fake_adapter = FakeDebugAdapter::default();
        let (session, step) = DebugSession::start(fake_adapter.client(), launch());
        let process = fake_adapter.next_start()?;
        let mut played = Self { fake_adapter, process, session, pending: VecDeque::new(), events: Vec::new(), finished_plans: Vec::new() };
        played.take(step);
        Some(played)
    }

    /// Starts a session and plays the debugger until the program runs, with the thread [`MAIN_THREAD`].
    fn start_running() -> Option<Self> {
        let mut played = Self::start()?;
        played.answer_next()?;
        played.report(DebugAdapterEvent::Initialized);
        played.answer_next()?;
        played.answer_next()?;
        played.report(DebugAdapterEvent::ProcessStarted { name: "dotnet".to_owned(), process_id: Some(20976) });
        played.report(DebugAdapterEvent::ThreadStarted { thread_id: MAIN_THREAD });
        Some(played)
    }

    /// Starts a session and plays the debugger until the program is paused at a breakpoint on [`MAIN_THREAD`] and the debugger has listed its frames, of
    /// which there are none.
    fn start_paused() -> Option<Self> {
        let mut played = Self::start_running()?;
        played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
        played.list_frames(&json!([]))?;
        Some(played)
    }

    /// Keeps what `step` holds: the answers to wait for and what happened.
    fn take(&mut self, step: DebugSessionStep) {
        self.pending.extend(step.pending);
        self.events.extend(step.events);
        self.finished_plans.extend(step.finished_plans);
    }

    /// Reports `event` to the session as the debugger's.
    fn report(&mut self, event: DebugAdapterEvent) {
        let step = self.session.handle_event(event);
        self.take(step);
    }

    /// Returns the next request that the session wrote to the debugger, with its sequence number; `None` when it wrote none in time.
    fn receive(&mut self) -> Option<(u64, AdapterRequest)> {
        self.process.receive_request()
    }

    /// Answers the request `request`, sent as `sequence`, with `body` as a debugger that did what was asked, and brings the oldest answer that the session
    /// waits for to the session.
    fn answer(&mut self, sequence: u64, request: &AdapterRequest, body: &Value) -> Option<()> {
        self.process.respond(sequence, request.command(), body).ok()?;
        self.deliver()
    }

    /// Brings the oldest answer that the session waits for to the session, once the debugger has given it.
    fn deliver(&mut self) -> Option<()> {
        let pending = self.pending.pop_front()?;
        let answer = self.fake_adapter.wait_for(pending.answer())?;
        let step = self.session.handle_answer(answer);
        self.take(step);
        Some(())
    }

    /// Answers the session's next request, which asks for the frames of the thread that paused, with `frames`, each as the protocol writes a frame, and
    /// returns the request.
    fn list_frames(&mut self, frames: &Value) -> Option<AdapterRequest> {
        let (sequence, request) = self.receive()?;
        let count = frames.as_array().map_or(0, Vec::len);
        self.answer(sequence, &request, &json!({"stackFrames": frames, "totalFrames": count}))?;
        Some(request)
    }

    /// Answers the session's next request, which tells the breakpoints of a source file, with `statuses`, each as the protocol writes what the debugger
    /// says about a breakpoint, and returns the request.
    fn answer_breakpoints(&mut self, statuses: &Value) -> Option<AdapterRequest> {
        let (sequence, request) = self.receive()?;
        self.answer(sequence, &request, &json!({"breakpoints": statuses}))?;
        Some(request)
    }

    /// Answers the session's next request as a debugger that did what was asked, and returns the request.
    fn answer_next(&mut self) -> Option<AdapterRequest> {
        let (sequence, request) = self.receive()?;
        self.answer(sequence, &request, &json!({}))?;
        Some(request)
    }

    /// Refuses the session's next request, saying `message`, and returns the request.
    fn refuse_next(&mut self, message: &str) -> Option<AdapterRequest> {
        let (sequence, request) = self.receive()?;
        self.process.refuse(sequence, request.command(), message).ok()?;
        self.deliver()?;
        Some(request)
    }

    /// Runs `command` on the session and keeps what its step holds; returns the command's error.
    fn run(&mut self, command: impl FnOnce(&mut DebugSession) -> Result<DebugSessionStep, DebugSessionError>) -> Result<(), DebugSessionError> {
        let step = command(&mut self.session)?;
        self.take(step);
        Ok(())
    }
}

/// Covers DEBUGRUN-076: a session is starting from the moment its program is handed to the debugger, and the first thing it does is open the conversation.
#[test]
fn start_when_called_should_be_starting_and_open_the_conversation_with_the_debugger() {
    // Arrange
    let mut played = PlayedSession::start().expect("the session starts its debugger");

    // Act
    let first = played.receive().map(|(_, request)| request);

    // Assert
    assert_eq!(first, Some(AdapterRequest::initialize()));
    assert_eq!(played.session.state(), &DebugSessionState::Starting);
    assert_eq!((played.pending.len(), played.events.len()), (1, 0));
    assert_eq!((played.session.process_id(), played.session.process_name(), played.session.pause_count()), (None, None, 0));
}

/// Covers DEBUGRUN-020 and DEBUGRUN-076: once the conversation is open, the program is handed to the debugger as it was given to the session, and
/// the session has begun from then on and says so.
#[test]
fn handle_answer_when_the_conversation_is_open_should_hand_the_program_to_the_debugger() {
    // Arrange
    let mut played = PlayedSession::start().expect("the session starts its debugger");
    let has_begun_before = played.session.has_begun();

    // Act
    let opened = played.answer_next();
    let second = played.receive().map(|(_, request)| request);

    // Assert
    assert_eq!(opened, Some(AdapterRequest::initialize()));
    assert_eq!(second, Some(AdapterRequest::Launch(launch())));
    assert_eq!(played.session.state(), &DebugSessionState::Starting);
    assert_eq!((has_begun_before, played.session.has_begun()), (false, true));
    assert_eq!(played.events, [DebugSessionEvent::StateChanged]);
}

/// Covers DEBUGRUN-076 and DEBUGRUN-077, with open question 6: a debugger that cannot be started, or that goes or refuses before it has taken up the
/// conversation, was never the debugger of a session. The session ends as not started, with the reason, and has not begun.
#[test]
fn handle_answer_and_handle_event_when_the_debugger_never_took_up_the_conversation_should_end_the_session_as_not_started() {
    // Arrange
    let failing = FakeDebugAdapter::default();
    failing.fail_next_start();
    let (mut not_started, first_step) = DebugSession::start(failing.client(), launch());
    let mut gone = PlayedSession::start().expect("the session starts its debugger");
    let mut refused = PlayedSession::start().expect("the session starts its debugger");

    // Act
    let answers = first_step.pending.into_iter().filter_map(|pending| failing.wait_for(pending.answer()));
    let not_started_events: Vec<_> = answers.flat_map(|answer| not_started.handle_answer(answer).events).collect();
    gone.report(DebugAdapterEvent::AdapterStopped { reason: "the debugger's process ended".to_owned() });
    let refused_request = refused.refuse_next("this debugger opens no conversation");

    // Assert
    assert_eq!((not_started_events, refused_request), (vec![DebugSessionEvent::StateChanged], Some(AdapterRequest::initialize())));
    let reason_of = |session: &DebugSession| match session.state() {
        DebugSessionState::Ended(DebugSessionEnd::DebuggerNotStarted { reason }) => Some(reason.clone()),
        DebugSessionState::Starting | DebugSessionState::Running | DebugSessionState::Paused { .. } | DebugSessionState::Ended(_) => None,
    };
    let reasons = [reason_of(&not_started), reason_of(&gone.session), reason_of(&refused.session)].map(Option::unwrap_or_default);
    let [cannot_start, has_gone, has_refused] = &reasons;
    assert_eq!(
        cannot_start, "the debugger could not be started: the fake debugger was told to fail this start",
        "an answer gives the reason as the event does"
    );
    assert!(has_gone.contains("the debugger's process ended") && has_refused.contains("this debugger opens no conversation"), "reasons: {reasons:?}");
    assert_eq!([not_started.has_begun(), gone.session.has_begun(), refused.session.has_begun()], [false; 3]);
    assert_eq!(gone.events, [DebugSessionEvent::StateChanged]);
}

/// Covers DEBUGRUN-026, DEBUGRUN-076 and AGENTS.md rule 30: what a debugger tells of a program before it was given one is forgotten once it is given the
/// program, so the session begins as every other does. When the debugger goes before that, the program was not started, whatever the debugger said of its end.
#[test]
fn handle_answer_when_the_debugger_told_of_a_program_before_it_was_given_one_should_begin_as_if_it_had_not() {
    // Arrange
    let mut begun = PlayedSession::start().expect("the session starts its debugger");
    let mut gone = PlayedSession::start().expect("the session starts its debugger");
    for played in [&mut begun, &mut gone] {
        played.report(DebugAdapterEvent::ProcessStarted { name: "dotnet".to_owned(), process_id: Some(20976) });
        played.report(DebugAdapterEvent::ThreadStarted { thread_id: MAIN_THREAD });
        played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
        played.report(DebugAdapterEvent::Exited { exit_code: 7 });
    }

    // Act
    let opened = begun.answer_next();
    gone.report(DebugAdapterEvent::AdapterStopped { reason: "the debugger exited".to_owned() });

    // Assert
    assert_eq!((opened, begun.session.has_begun()), (Some(AdapterRequest::initialize()), true));
    assert_eq!(begun.session.state(), &DebugSessionState::Starting);
    assert_eq!((begun.session.process_id(), begun.session.process_name(), begun.session.pause_count()), (None, None, 0));
    let not_started = DebugSessionState::Ended(DebugSessionEnd::DebuggerNotStarted { reason: "the debugger exited".to_owned() });
    assert_eq!(gone.session.state(), &not_started);
    begun.report(DebugAdapterEvent::Terminated);
    assert_eq!(begun.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: None }), "the exit code is of no program");
}
/// Covers DEBUGRUN-161: a running and a paused program are detached the same way, asked for once; the end of debugging that the debugger tells meanwhile is no
/// end of the program, and the session has ended as detached once the debugger has answered.
#[test]
fn detach_when_the_program_was_started_should_end_the_session_once_the_debugger_has_let_go() {
    for is_paused in [false, true] {
        // Arrange
        let started = if is_paused { PlayedSession::start_paused() } else { PlayedSession::start_running() };
        let mut played = started.expect("the program is there");

        // Act
        let asked = [played.run(DebugSession::detach), played.run(DebugSession::detach)];
        played.report(DebugAdapterEvent::Terminated);
        let has_waited = !matches!(played.session.state(), DebugSessionState::Ended(_)) && played.pending.len() == 1;
        let request = played.answer_next();

        // Assert
        assert_eq!(asked, [Ok(()), Ok(())]);
        assert!(has_waited, "the session ended before the debugger had let go");
        assert_eq!(request, Some(AdapterRequest::Disconnect { should_end_program: false }));
        assert_eq!(played.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Detached));
    }
}

/// Covers DEBUGRUN-161: when the debugger refuses, the program is debugged as before and can be detached again; one that ends meanwhile has ended.
#[test]
fn detach_when_the_debugger_refuses_or_the_program_ends_should_not_end_as_detached() {
    // Arrange
    let mut refused = PlayedSession::start_paused().expect("the program pauses");
    let mut ended = PlayedSession::start_running().expect("the program runs");
    refused.events.clear();

    // Act
    refused.run(DebugSession::detach).expect("the paused program can be detached");
    refused.refuse_next("not now").expect("the session asks the debugger");
    let again = refused.run(DebugSession::detach);
    ended.run(DebugSession::detach).expect("the running program can be detached");
    ended.report(DebugAdapterEvent::Exited { exit_code: 3 });
    ended.report(DebugAdapterEvent::Terminated);

    // Assert
    assert_eq!(refused.events, [DebugSessionEvent::CommandRefused { reason: "The program could not be detached: not now".to_owned() }]);
    assert_eq!(again, Ok(()));
    assert_eq!(refused.session.state(), &paused_state(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    assert_eq!(ended.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: Some(3) }));
}

/// Covers DEBUGRUN-161: the debugger's process may go before its answer is read, and the program runs on all the same.
#[test]
fn handle_event_when_the_debugger_goes_after_it_has_let_go_should_end_as_detached() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    played.run(DebugSession::detach).expect("the running program can be detached");
    let (sequence, request) = played.receive().expect("the session asks the debugger");
    played.process.respond(sequence, request.command(), &json!({})).expect("the client reads");
    let pending = played.pending.pop_front().expect("the session waits for the answer");
    let answer = played.fake_adapter.wait_for(pending.answer()).expect("the answer comes");

    // Act
    played.report(DebugAdapterEvent::AdapterStopped { reason: "the debugger's process ended".to_owned() });
    let late = played.session.handle_answer(answer);

    // Assert
    assert_eq!(played.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Detached));
    assert!(late.events.is_empty(), "{:?}", late.events);
}

/// Covers DEBUGRUN-161: a program that was not started yet, or that is not there any more, cannot be detached.
#[test]
fn detach_when_no_program_was_started_should_fail_and_ask_nothing() {
    // Arrange
    let mut starting = PlayedSession::start().expect("the session starts its debugger");
    let mut ended = PlayedSession::start_running().expect("the program runs");
    let stopped = ended.session.stop();
    ended.take(stopped);
    let waiting = starting.pending.len();

    // Act
    let results = [starting.run(DebugSession::detach), ended.run(DebugSession::detach)];

    // Assert
    assert!(results.iter().all(|result| matches!(result, Err(DebugSessionError::NotRunning { .. }))), "{results:?}");
    assert_eq!(starting.pending.len(), waiting);
}

/// Covers DEBUGRUN-153: when the user turns to another program, what is evaluated is given up, what was asked about variables is cancelled without a word, and
/// the program stays paused.
#[test]
fn leave_when_the_program_is_paused_should_give_up_what_was_asked_and_stay_paused() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program pauses");
    let frame_id = CallFrameId::new(1);
    played.run(|session| session.evaluate(9, "count".to_owned(), frame_id)).expect("an expression can be evaluated");
    played.run(|session| session.list_scopes(frame_id)).expect("the scopes can be asked for");
    played.events.clear();

    // Act
    let step = played.session.leave();
    let has_anything_left = played.session.cancel_variables();

    // Assert
    assert_eq!(step.events, [DebugSessionEvent::ExpressionEvaluated { number: 9, answer: ExpressionAnswer::RanOn }]);
    assert!(!has_anything_left);
    assert_eq!(played.session.state(), &paused_state(PauseReason::Breakpoint, Some(MAIN_THREAD)));
}

/// Covers DEBUGRUN-155: a place to run to is forgotten for a program that never came to it, and the debugger is told.
#[test]
fn cancel_destination_when_the_program_runs_to_a_place_should_take_it_from_the_debugger() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    let source = SourceFile { name: "Order.cs".to_owned(), path: "Order.cs".to_owned() };
    let set = played.session.set_destination(RunDestination { source: source.clone(), line: 7, is_forced: false });
    played.take(set);
    played.answer_breakpoints(&json!([{"id": 1, "verified": true, "line": 7}])).expect("the debugger is told the place");

    // Act
    let step = played.session.cancel_destination();
    played.take(step);
    let again = played.session.cancel_destination();

    // Assert
    let told = played.receive().map(|(_, request)| request);
    assert_eq!(told, Some(AdapterRequest::SetBreakpoints { source, breakpoints: Vec::new() }));
    assert!(again.pending.is_empty(), "the debugger is told twice");
}

/// Covers DEBUGRUN-083: the words of the debugger are one short line in the reason, whether it refused the program or broke down, and Rustide's own words
/// before them stay whole.
#[test]
fn handle_answer_and_handle_event_when_the_words_of_the_debugger_are_long_should_give_a_reason_of_one_short_line() {
    // Arrange
    let words = format!("first\r\nsecond\u{1b}[31m{}", "x".repeat(10_000));
    let mut refused = PlayedSession::start().expect("the session starts its debugger");
    refused.answer_next().expect("the session opens the conversation");
    let mut broken = PlayedSession::start_running().expect("the program runs");

    // Act
    refused.refuse_next(&words).expect("the session hands the program to the debugger");
    broken.report(DebugAdapterEvent::AdapterStopped { reason: words });

    // Assert
    for session in [&refused.session, &broken.session] {
        let DebugSessionState::Ended(DebugSessionEnd::DebuggerFailed { reason }) = session.state() else {
            panic!("the session has not ended as failed: {:?}", session.state())
        };
        let start = reason.find("first second [31mx").expect("the reason has the words in one line");
        assert_eq!(reason.chars().skip(start).count(), 4_096);
        assert!(!reason.contains(char::is_control));
    }
}

/// Covers DEBUGRUN-020: the program is let go once the debugger has taken it and has said that it is ready, in whichever order the two come.
#[test]
fn handle_answer_when_the_debugger_was_ready_before_it_took_the_program_should_let_the_program_start() {
    // Arrange
    let mut played = PlayedSession::start().expect("the session starts its debugger");
    played.answer_next().expect("the session opens the conversation");
    played.report(DebugAdapterEvent::Initialized);

    // Act
    let launched = played.answer_next();
    let third = played.receive().map(|(_, request)| request);

    // Assert
    assert_eq!(launched, Some(AdapterRequest::Launch(launch())));
    assert_eq!(third, Some(AdapterRequest::ConfigurationDone));
    assert_eq!(played.session.state(), &DebugSessionState::Starting);
}

/// Covers DEBUGRUN-020, the other order: the debugger says that it is ready after it took the program.
#[test]
fn handle_event_when_the_debugger_is_ready_after_it_took_the_program_should_let_the_program_start() {
    // Arrange
    let mut played = PlayedSession::start().expect("the session starts its debugger");
    played.answer_next().expect("the session opens the conversation");
    played.answer_next().expect("the session hands the program to the debugger");
    let waiting_before = played.pending.len();

    // Act
    played.report(DebugAdapterEvent::Initialized);
    let third = played.receive().map(|(_, request)| request);
    played.report(DebugAdapterEvent::Initialized);

    // Assert
    assert_eq!(waiting_before, 0, "nothing is asked before the debugger is ready");
    assert_eq!(third, Some(AdapterRequest::ConfigurationDone));
    assert_eq!(played.pending.len(), 1, "the debugger is told once, however often it says that it is ready");
}

/// Covers DEBUGRUN-076 and AGENTS.md rule 30: the session runs once the debugger has reported the program's process, not when it was asked to start it.
#[test]
fn handle_event_when_the_debugger_reports_the_process_should_be_running_with_that_process() {
    // Arrange
    let mut played = PlayedSession::start().expect("the session starts its debugger");
    played.answer_next().expect("the session opens the conversation");
    played.report(DebugAdapterEvent::Initialized);
    played.answer_next().expect("the session hands the program to the debugger");
    let asked = played.receive().map(|(_, request)| request);
    let (before, events_before) = (played.session.state().clone(), played.events.len());

    // Act
    played.report(DebugAdapterEvent::ProcessStarted { name: "dotnet".to_owned(), process_id: Some(20976) });

    // Assert
    assert_eq!((asked, before), (Some(AdapterRequest::ConfigurationDone), DebugSessionState::Starting));
    assert_eq!(played.session.state(), &DebugSessionState::Running);
    assert_eq!((played.session.process_name(), played.session.process_id()), (Some("dotnet"), Some(20976)));
    assert_eq!(played.events.get(events_before..), Some([DebugSessionEvent::StateChanged].as_slice()));
}

/// Covers DEBUGRUN-076: a debugger that has answered that nothing more is to be set has let the program go, so the session runs from then on, also when
/// the debugger has not told the program's process, which it tells nothing of until then.
#[test]
fn handle_answer_when_the_debugger_has_answered_that_nothing_more_is_to_be_set_should_be_running() {
    // Arrange
    let mut played = PlayedSession::start().expect("the session starts its debugger");
    played.answer_next().expect("the session opens the conversation");
    played.report(DebugAdapterEvent::Initialized);
    played.answer_next().expect("the session hands the program to the debugger");
    let (before, events_before) = (played.session.state().clone(), played.events.len());

    // Act
    let answered = played.answer_next();

    // Assert
    assert_eq!((answered, before), (Some(AdapterRequest::ConfigurationDone), DebugSessionState::Starting));
    assert_eq!(played.session.state(), &DebugSessionState::Running);
    assert_eq!((played.session.process_name(), played.session.process_id()), (None, None));
    assert_eq!(played.events.get(events_before..), Some([DebugSessionEvent::StateChanged].as_slice()));
}

/// Covers DEBUGRUN-026 and DEBUGRUN-077: a debugger that refuses to take the program ends the session as failed, with its own words, and is ended.
#[test]
fn handle_answer_when_the_debugger_refuses_the_program_should_end_the_session_as_failed_and_end_the_debugger() {
    // Arrange
    let mut played = PlayedSession::start().expect("the session starts its debugger");
    played.answer_next().expect("the session opens the conversation");
    let events_before = played.events.len();

    // Act
    let refused = played.refuse_next("Shop.App.dll was not found");

    // Assert
    assert_eq!(refused, Some(AdapterRequest::Launch(launch())));
    let DebugSessionState::Ended(DebugSessionEnd::DebuggerFailed { reason }) = played.session.state() else {
        panic!("the session has not ended as failed: {:?}", played.session.state())
    };
    assert!(reason.contains("Shop.App.dll was not found"), "reason: {reason}");
    assert_eq!(played.events.get(events_before..), Some([DebugSessionEvent::StateChanged].as_slice()));
    assert!(played.process.wait_until_closed(), "the debugger is ended with the session");
}

/// Covers DEBUGRUN-001 and DEBUGRUN-076: a pause puts the session into the paused state with the reason, the thread and the debugger's words, and is
/// counted.
#[test]
fn handle_event_when_the_program_pauses_should_be_paused_for_that_reason_and_count_the_pause() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    let events_before = played.events.len();
    let pause = DebugAdapterEvent::Paused {
        reason: PauseReason::Exception,
        thread_id: Some(MAIN_THREAD),
        text: Some("System.Exception".to_owned()),
        are_all_threads_paused: true,
    };

    // Act
    played.report(pause);

    // Assert
    let expected = DebugSessionState::Paused { reason: PauseReason::Exception, thread_id: Some(MAIN_THREAD), text: Some("System.Exception".to_owned()) };
    assert_eq!(played.session.state(), &expected);
    assert_eq!(played.session.pause_count(), 1);
    assert_eq!(played.events.get(events_before..), Some([DebugSessionEvent::StateChanged].as_slice()));
}

/// Covers DEBUGRUN-001: when the debugger says that the program runs on, the session runs again, and the pauses stay counted.
#[test]
fn handle_event_when_the_program_runs_on_should_be_running_again() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");

    // Act
    played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });
    let first_run = played.session.state().clone();
    played.report(paused(PauseReason::Step, Some(MAIN_THREAD)));

    // Assert
    assert_eq!(first_run, DebugSessionState::Running);
    assert_eq!(played.session.state(), &paused_state(PauseReason::Step, Some(MAIN_THREAD)));
    assert_eq!(played.session.pause_count(), 2);
}

/// Covers DEBUGRUN-006: what the program writes is handed on in whole lines, in the order it came, each category by itself, and what is left of a line
/// when the session ends is handed on then.
#[test]
fn handle_event_when_the_program_writes_should_hand_on_whole_lines_and_the_rest_when_the_session_ends() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    let events_before = played.events.len();
    let written = |category, text: &str| DebugAdapterEvent::Output { category, text: text.to_owned() };

    // Act
    played.report(written(OutputCategory::StandardOutput, "3 it"));
    played.report(written(OutputCategory::StandardError, "no stock\r\nfor "));
    played.report(written(OutputCategory::StandardOutput, "ems\ntotal 435\nbye"));
    played.report(DebugAdapterEvent::Exited { exit_code: 0 });
    played.report(DebugAdapterEvent::Terminated);

    // Assert
    let output = |category, text: &str| DebugSessionEvent::Output { category, text: text.to_owned() };
    let expected = [
        output(OutputCategory::StandardError, "no stock\r\n"),
        output(OutputCategory::StandardOutput, "3 items\ntotal 435\n"),
        output(OutputCategory::StandardOutput, "bye"),
        output(OutputCategory::StandardError, "for "),
        DebugSessionEvent::StateChanged,
    ];
    assert_eq!(played.events.get(events_before..), Some(expected.as_slice()));
}

/// Covers DEBUGRUN-025: loaded modules and ended threads are reported, with the debugger's own words about the symbols.
#[test]
fn handle_event_when_a_module_is_loaded_or_a_thread_ends_should_report_it() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    let events_before = played.events.len();
    let path = "C:/dotnet/System.Runtime.dll";

    // Act
    played.report(DebugAdapterEvent::ModuleLoaded {
        id: "{5f1c}".to_owned(),
        name: "System.Runtime.dll".to_owned(),
        path: path.to_owned(),
        symbol_status: Some("Symbols not found.".to_owned()),
    });
    played.report(DebugAdapterEvent::ModuleUnloaded { name: "System.Runtime.dll".to_owned(), path: path.to_owned() });
    played.report(DebugAdapterEvent::ThreadStarted { thread_id: DebuggedThreadId::new(7) });
    played.report(DebugAdapterEvent::ThreadExited { thread_id: DebuggedThreadId::new(7) });

    // Assert
    let expected = [
        DebugSessionEvent::ModuleLoaded { name: "System.Runtime.dll".to_owned(), path: path.to_owned(), symbol_status: Some("Symbols not found.".to_owned()) },
        DebugSessionEvent::ThreadEnded { thread_id: DebuggedThreadId::new(7) },
    ];
    assert_eq!(played.events.get(events_before..), Some(expected.as_slice()));
    assert_eq!(played.session.state(), &DebugSessionState::Running);
}

/// Covers DEBUGRUN-023: when the program ends by itself, the session ends with its exit code, and the debugger is ended.
#[test]
fn handle_event_when_the_program_ends_by_itself_should_end_the_session_with_the_exit_code_and_end_the_debugger() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");

    // Act
    played.report(DebugAdapterEvent::Exited { exit_code: 3 });
    let after_exit = played.session.state().clone();
    played.report(DebugAdapterEvent::Terminated);

    // Assert
    assert_eq!(after_exit, DebugSessionState::Running, "the session ends when the debugger says that debugging is over");
    assert_eq!(played.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: Some(3) }));
    assert_eq!(played.events.last(), Some(&DebugSessionEvent::StateChanged));
    assert!(played.process.wait_until_closed(), "the debugger is ended with the session");
}

/// Covers DEBUGRUN-023: a debugger that says debugging is over without an exit code ends the session without one.
#[test]
fn handle_event_when_debugging_is_over_without_an_exit_code_should_end_the_session_without_one() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");

    // Act
    played.report(DebugAdapterEvent::Terminated);

    // Assert
    assert_eq!(played.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: None }));
}

/// Covers DEBUGRUN-026: when the debugger stops by itself, the session ends as failed with the reason; when the program had ended before, it ended by
/// itself.
#[test]
fn handle_event_when_the_debugger_stops_should_end_the_session_as_failed_unless_the_program_had_ended() {
    // Arrange
    let mut broken = PlayedSession::start_running().expect("the program runs");
    let mut ended = PlayedSession::start_running().expect("the program runs");
    ended.report(DebugAdapterEvent::Exited { exit_code: 1 });
    let stopped = || DebugAdapterEvent::AdapterStopped { reason: "the debugger exited".to_owned() };

    // Act
    broken.report(stopped());
    ended.report(stopped());

    // Assert
    let failed = DebugSessionState::Ended(DebugSessionEnd::DebuggerFailed { reason: "the debugger exited".to_owned() });
    assert_eq!(broken.session.state(), &failed);
    assert_eq!(ended.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: Some(1) }));
}

/// Covers DEBUGRUN-026: whatever comes after the end, from a debugger that is being ended, changes nothing and asks nothing.
#[test]
fn handle_event_when_the_session_has_ended_should_change_nothing() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    let stopped = played.session.stop();
    played.take(stopped);
    let events_before = played.events.len();
    let late = [
        DebugAdapterEvent::AdapterStopped { reason: "Rustide ended the session".to_owned() },
        DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) },
        paused(PauseReason::Step, Some(MAIN_THREAD)),
        DebugAdapterEvent::Output { category: OutputCategory::StandardOutput, text: "late\n".to_owned() },
        DebugAdapterEvent::Exited { exit_code: 9 },
        DebugAdapterEvent::Terminated,
    ];

    // Act
    for event in late {
        played.report(event);
    }

    // Assert
    assert_eq!(played.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Stopped));
    assert_eq!((played.events.len(), played.pending.len(), played.session.pause_count()), (events_before, 0, 1));
}

/// Covers DEBUGRUN-024 and AGENTS.md rule 30: Break All asks the debugger to pause a thread that it told, and the session keeps running until the debugger
/// says that the program has paused.
#[test]
fn pause_when_the_program_runs_should_ask_the_debugger_and_keep_running_until_it_says_that_the_program_paused() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");

    // Act
    let outcome = played.run(DebugSession::pause);
    let asked = played.answer_next();
    let after_answer = played.session.state().clone();
    played.report(paused(PauseReason::Requested, Some(MAIN_THREAD)));

    // Assert
    assert_eq!(outcome, Ok(()));
    assert_eq!(asked, Some(AdapterRequest::Pause { thread_id: MAIN_THREAD }));
    assert_eq!(after_answer, DebugSessionState::Running);
    assert_eq!(played.session.state(), &paused_state(PauseReason::Requested, Some(MAIN_THREAD)));
}

/// Covers DEBUGRUN-024: when the debugger has told no thread yet, the session asks for the threads first and pauses the first of them.
#[test]
fn pause_when_no_thread_is_known_should_ask_for_the_threads_first() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    played.report(DebugAdapterEvent::ThreadExited { thread_id: MAIN_THREAD });

    // Act
    let outcome = played.run(DebugSession::pause);
    let asked_first = played.receive();
    let answered = asked_first.as_ref().and_then(|(sequence, request)| {
        played.answer(*sequence, request, &json!({"threads": [{"id": 31540, "name": "Main Thread"}, {"id": 7, "name": "Worker"}]}))
    });
    let asked_then = played.receive().map(|(_, request)| request);

    // Assert
    assert_eq!(outcome, Ok(()));
    assert_eq!(asked_first.map(|(_, request)| request), Some(AdapterRequest::Threads));
    assert_eq!(answered, Some(()));
    assert_eq!(asked_then, Some(AdapterRequest::Pause { thread_id: DebuggedThreadId::new(31540) }));
}

/// Covers DEBUGRUN-024 and AGENTS.md rule 30: a program without a thread cannot be paused, and the session says so instead of doing nothing silently.
#[test]
fn pause_when_the_program_has_no_thread_should_report_that_it_was_not_paused() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    played.report(DebugAdapterEvent::ThreadExited { thread_id: MAIN_THREAD });
    let events_before = played.events.len();

    // Act
    let outcome = played.run(DebugSession::pause);
    let asked = played.receive();
    let answered = asked.as_ref().and_then(|(sequence, request)| played.answer(*sequence, request, &json!({"threads": []})));

    // Assert
    assert_eq!((outcome, answered), (Ok(()), Some(())));
    assert!(matches!(played.events.get(events_before..), Some([DebugSessionEvent::CommandRefused { .. }])), "events: {:?}", played.events);
    assert_eq!((played.session.state(), played.pending.len()), (&DebugSessionState::Running, 0));
}

/// Covers DEBUGRUN-075: Break All fails in every state but running, says the state, and asks the debugger nothing.
#[test]
fn pause_when_the_program_does_not_run_should_fail_with_the_state_and_change_nothing() {
    // Arrange
    let mut starting = PlayedSession::start().expect("the session starts its debugger");
    let mut paused_session = PlayedSession::start_paused().expect("the program is paused");
    let mut ended = PlayedSession::start_running().expect("the program runs");
    let stopped = ended.session.stop();
    ended.take(stopped);

    for (played, expected) in [(&mut starting, "starting"), (&mut paused_session, "paused"), (&mut ended, "stopped")] {
        let state_before = played.session.state().clone();
        let waiting_before = played.pending.len();

        // Act
        let outcome = played.run(DebugSession::pause);

        // Assert
        assert_eq!(outcome, Err(DebugSessionError::NotRunning { state: state_before.clone() }), "state: {expected}");
        assert_eq!(outcome.err().map(|error| error.to_string().contains(expected)), Some(true), "the error names the state {expected}");
        assert_eq!((played.session.state(), played.pending.len()), (&state_before, waiting_before), "state: {expected}");
    }
}

/// Covers DEBUGRUN-075 and AGENTS.md rule 30: Continue asks the debugger to let the thread that paused run on, and the session stays paused until the
/// debugger has said that the program runs.
#[test]
fn resume_when_the_program_is_paused_should_ask_the_debugger_and_stay_paused_until_it_answers() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    let events_before = played.events.len();

    // Act
    let outcome = played.run(DebugSession::resume);
    let asked = played.receive();
    let before_answer = played.session.state().clone();
    let answered = asked.as_ref().and_then(|(sequence, request)| played.answer(*sequence, request, &json!({"allThreadsContinued": true})));

    // Assert
    assert_eq!((outcome, answered), (Ok(()), Some(())));
    assert_eq!(asked.map(|(_, request)| request), Some(AdapterRequest::Resume { thread_id: MAIN_THREAD }));
    assert_eq!(before_answer, paused_state(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    assert_eq!(played.session.state(), &DebugSessionState::Running);
    assert_eq!(played.events.get(events_before..), Some([DebugSessionEvent::StateChanged, DebugSessionEvent::FramesChanged].as_slice()));
}

/// Covers DEBUGRUN-076: an answer that comes after the program has paused again says nothing about that pause, so the session stays paused.
#[test]
fn resume_when_the_program_has_paused_again_before_the_answer_came_should_stay_paused() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    played.run(DebugSession::resume).expect("a paused program can run on");
    let asked = played.receive().expect("the session asks the debugger");

    // Act
    played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });
    played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    let answered = played.answer(asked.0, &asked.1, &json!({}));

    // Assert
    assert_eq!(answered, Some(()));
    assert_eq!(played.session.state(), &paused_state(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    assert_eq!(played.session.pause_count(), 2);
}

/// Covers DEBUGRUN-075: Continue fails in every state but paused, says the state, and asks the debugger nothing.
#[test]
fn resume_when_the_program_is_not_paused_should_fail_with_the_state_and_change_nothing() {
    // Arrange
    let mut starting = PlayedSession::start().expect("the session starts its debugger");
    let mut running = PlayedSession::start_running().expect("the program runs");
    let mut ended = PlayedSession::start_paused().expect("the program is paused");
    let stopped = ended.session.stop();
    ended.take(stopped);

    for (played, expected) in [(&mut starting, "starting"), (&mut running, "running"), (&mut ended, "stopped")] {
        let state_before = played.session.state().clone();
        let waiting_before = played.pending.len();

        // Act
        let outcome = played.run(DebugSession::resume);

        // Assert
        assert_eq!(outcome, Err(DebugSessionError::NotPaused { state: state_before.clone() }), "state: {expected}");
        assert_eq!(outcome.err().map(|error| error.to_string().contains(expected)), Some(true), "the error names the state {expected}");
        assert_eq!((played.session.state(), played.pending.len()), (&state_before, waiting_before), "state: {expected}");
    }
}

/// Covers DEBUGRUN-075: while the debugger has not answered, a second Continue fails and asks nothing; after a new pause it can be asked again.
#[test]
fn resume_when_the_debugger_was_asked_already_should_fail_until_the_program_has_paused_again() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    played.run(DebugSession::resume).expect("a paused program can run on");

    // Act
    let second = played.run(DebugSession::resume);
    let waiting_after_second = played.pending.len();
    played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });
    played.report(paused(PauseReason::Step, Some(MAIN_THREAD)));
    let waiting_before_third = played.pending.len();
    let third = played.run(DebugSession::resume);

    // Assert
    assert_eq!(second, Err(DebugSessionError::AlreadyResuming));
    assert_eq!(waiting_after_second, 1);
    assert_eq!((third, played.pending.len() > waiting_before_third), (Ok(()), true));
}

/// Covers DEBUGRUN-075: a pause whose thread the debugger did not tell runs on by a thread that it told before; with none, Continue fails.
#[test]
fn resume_when_the_pause_names_no_thread_should_use_a_known_thread_or_fail_without_one() {
    // Arrange
    let mut with_thread = PlayedSession::start_running().expect("the program runs");
    with_thread.report(paused(PauseReason::Requested, None));
    let mut without_thread = PlayedSession::start_running().expect("the program runs");
    without_thread.report(DebugAdapterEvent::ThreadExited { thread_id: MAIN_THREAD });
    without_thread.report(paused(PauseReason::Requested, None));
    with_thread.list_frames(&json!([])).expect("the session asks for the frames by the thread it knows");

    // Act
    let known = with_thread.run(DebugSession::resume);
    let asked = with_thread.receive().map(|(_, request)| request);
    let unknown = without_thread.run(DebugSession::resume);

    // Assert
    assert_eq!((known, asked), (Ok(()), Some(AdapterRequest::Resume { thread_id: MAIN_THREAD })));
    assert_eq!((unknown, without_thread.pending.len()), (Err(DebugSessionError::NoThreadKnown), 0));
}

/// Covers DEBUGRUN-075 and AGENTS.md rule 30: when the debugger refuses to let the program run on or to pause it, the session stays as it was, reports the
/// refusal with the debugger's words, and takes the command again.
#[test]
fn resume_and_pause_when_the_debugger_refuses_should_stay_as_they_were_and_report_the_refusal() {
    // Arrange
    let mut paused_session = PlayedSession::start_paused().expect("the program is paused");
    let mut running = PlayedSession::start_running().expect("the program runs");
    let (paused_before, running_before) = (paused_session.events.len(), running.events.len());

    // Act
    let resumed = paused_session.run(DebugSession::resume);
    let refused_resume = paused_session.refuse_next("the process is busy");
    let resumed_again = paused_session.run(DebugSession::resume);
    let paused_outcome = running.run(DebugSession::pause);
    let refused_pause = running.refuse_next("no managed thread");

    // Assert
    assert_eq!((resumed, resumed_again, paused_outcome), (Ok(()), Ok(()), Ok(())));
    assert_eq!(refused_resume, Some(AdapterRequest::Resume { thread_id: MAIN_THREAD }));
    assert_eq!(refused_pause, Some(AdapterRequest::Pause { thread_id: MAIN_THREAD }));
    assert_eq!(paused_session.session.state(), &paused_state(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    assert_eq!(running.session.state(), &DebugSessionState::Running);
    for (events, words) in [(paused_session.events.get(paused_before..), "the process is busy"), (running.events.get(running_before..), "no managed thread")] {
        let Some([DebugSessionEvent::CommandRefused { reason }]) = events else { panic!("one refusal is reported: {events:?}") };
        assert!(reason.contains(words), "reason: {reason}");
    }
}

/// Covers DEBUGRUN-022: Stop Debugging ends the session at once, in every state, and ends the debugger without asking it.
#[test]
fn stop_when_the_session_has_not_ended_should_end_it_at_once_and_end_the_debugger() {
    // Arrange
    let starting = PlayedSession::start().expect("the session starts its debugger");
    let running = PlayedSession::start_running().expect("the program runs");
    let paused_session = PlayedSession::start_paused().expect("the program is paused");

    for mut played in [starting, running, paused_session] {
        let events_before = played.events.len();

        // Act
        let step = played.session.stop();
        played.take(step);

        // Assert
        assert_eq!(played.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Stopped));
        assert_eq!(played.events.get(events_before), Some(&DebugSessionEvent::StateChanged));
        assert!(played.process.wait_until_closed(), "the debugger is ended with the session");
    }
}

/// Covers DEBUGRUN-022: stopping a session that has ended changes nothing, so that the way it ended stays known.
#[test]
fn stop_when_the_session_has_ended_should_change_nothing() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    played.report(DebugAdapterEvent::Exited { exit_code: 3 });
    played.report(DebugAdapterEvent::Terminated);
    let events_before = played.events.len();

    // Act
    let step = played.session.stop();
    played.take(step);

    // Assert
    assert_eq!(played.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: Some(3) }));
    assert_eq!(played.events.len(), events_before);
}

/// Covers DEBUGRUN-026: an answer that says the debugger is gone ends the session as failed, whether or not the event that says so has come.
#[test]
fn handle_answer_when_the_debugger_is_gone_should_end_the_session_as_failed() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    played.run(DebugSession::resume).expect("a paused program can run on");
    played.receive().expect("the session asks the debugger");

    // Act
    played.process.send_bytes(b"this is no message of the protocol\r\n").expect("the client reads");
    let delivered = played.deliver();

    // Assert
    assert_eq!(delivered, Some(()));
    assert!(matches!(played.session.state(), DebugSessionState::Ended(DebugSessionEnd::DebuggerFailed { .. })), "state: {:?}", played.session.state());
}

/// Covers DEBUGRUN-030 and AGENTS.md rule 30: each step asks the debugger for exactly that step on the thread that paused, and the session stays paused
/// until the debugger has said that the program runs; the pause that ends the step is counted like every other.
#[test]
fn step_when_the_program_is_paused_should_ask_the_debugger_for_that_step_and_follow_what_it_says() {
    // Arrange
    let cases = [
        (DebugStepKind::Into, AdapterRequest::StepInto { thread_id: MAIN_THREAD }),
        (DebugStepKind::Over, AdapterRequest::StepOver { thread_id: MAIN_THREAD }),
        (DebugStepKind::Out, AdapterRequest::StepOut { thread_id: MAIN_THREAD }),
    ];

    for (kind, expected) in cases {
        let mut played = PlayedSession::start_paused().expect("the program is paused");

        // Act
        let outcome = played.run(|session| session.step(kind));
        let asked = played.receive();
        let before_answer = played.session.state().clone();
        played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });
        let while_stepping = played.session.state().clone();
        let answered = asked.as_ref().and_then(|(sequence, request)| played.answer(*sequence, request, &json!({})));
        played.report(paused(PauseReason::Step, Some(MAIN_THREAD)));

        // Assert
        assert_eq!((outcome, answered), (Ok(()), Some(())), "case: {kind:?}");
        assert_eq!(asked.map(|(_, request)| request), Some(expected), "case: {kind:?}");
        assert_eq!(before_answer, paused_state(PauseReason::Breakpoint, Some(MAIN_THREAD)), "case: {kind:?}");
        assert_eq!(while_stepping, DebugSessionState::Running, "case: {kind:?}");
        assert_eq!(played.session.state(), &paused_state(PauseReason::Step, Some(MAIN_THREAD)), "case: {kind:?}");
        assert_eq!(played.session.pause_count(), 2, "case: {kind:?}");
    }
}

/// Covers DEBUGRUN-075: a step fails in every state but paused, says the state, and asks the debugger nothing.
#[test]
fn step_when_the_program_is_not_paused_should_fail_with_the_state_and_change_nothing() {
    // Arrange
    let mut starting = PlayedSession::start().expect("the session starts its debugger");
    let mut running = PlayedSession::start_running().expect("the program runs");
    let mut ended = PlayedSession::start_paused().expect("the program is paused");
    let stopped = ended.session.stop();
    ended.take(stopped);

    for (played, expected) in [(&mut starting, "starting"), (&mut running, "running"), (&mut ended, "stopped")] {
        let state_before = played.session.state().clone();
        let waiting_before = played.pending.len();

        // Act
        let outcome = played.run(|session| session.step(DebugStepKind::Over));

        // Assert
        assert_eq!(outcome, Err(DebugSessionError::NotPaused { state: state_before.clone() }), "state: {expected}");
        assert_eq!(outcome.err().map(|error| error.to_string().contains(expected)), Some(true), "the error names the state {expected}");
        assert_eq!((played.session.state(), played.pending.len()), (&state_before, waiting_before), "state: {expected}");
    }
}

/// Covers DEBUGRUN-075: while the debugger has not answered a step or Continue, neither of them can be asked again.
#[test]
fn step_when_the_debugger_was_asked_to_let_the_program_run_should_fail_until_the_program_has_paused_again() {
    // Arrange
    let mut stepped = PlayedSession::start_paused().expect("the program is paused");
    stepped.run(|session| session.step(DebugStepKind::Into)).expect("a paused program can take a step");
    let mut resumed = PlayedSession::start_paused().expect("the program is paused");
    resumed.run(DebugSession::resume).expect("a paused program can run on");

    // Act
    let resume_after_step = stepped.run(DebugSession::resume);
    let step_after_step = stepped.run(|session| session.step(DebugStepKind::Out));
    let step_after_resume = resumed.run(|session| session.step(DebugStepKind::Over));

    // Assert
    assert_eq!(resume_after_step, Err(DebugSessionError::AlreadyResuming));
    assert_eq!(step_after_step, Err(DebugSessionError::AlreadyResuming));
    assert_eq!(step_after_resume, Err(DebugSessionError::AlreadyResuming));
    assert_eq!((stepped.pending.len(), resumed.pending.len()), (1, 1));
}

/// Covers DEBUGRUN-075 and AGENTS.md rule 30: when the debugger refuses a step, the session stays paused, reports the refusal with the debugger's words,
/// and a step can be asked again.
#[test]
fn step_when_the_debugger_refuses_should_stay_paused_and_report_the_refusal() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    played.run(|session| session.step(DebugStepKind::Out)).expect("a paused program can take a step");

    // Act
    let refused = played.refuse_next("the thread is not in managed code");
    let again = played.run(|session| session.step(DebugStepKind::Over));

    // Assert
    assert_eq!(refused, Some(AdapterRequest::StepOut { thread_id: MAIN_THREAD }));
    assert_eq!(played.session.state(), &paused_state(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    let reported = played.events.iter().any(
        |event| matches!(event, DebugSessionEvent::CommandRefused { reason } if reason.contains("step") && reason.contains("the thread is not in managed code")),
    );
    assert!(reported, "events: {:?}", played.events);
    assert_eq!(again, Ok(()));
}

/// Covers DEBUGRUN-042: after a step or Continue the session knows how long the program took to pause again, whatever paused it. The first pause has no such
/// time, and none is told while the program runs.
#[test]
fn elapsed_time_when_the_program_pauses_after_a_step_or_continue_should_be_known_until_it_runs_on() {
    // Arrange
    let commands: [(&str, SessionCommand); 2] = [("step", |session| session.step(DebugStepKind::Over)), ("continue", DebugSession::resume)];
    for (case, command) in commands {
        let mut played = PlayedSession::start_paused().expect("the program is paused");
        let at_first_pause = played.session.elapsed_time();

        // Act
        played.run(command).expect("a paused program can go on");
        played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });
        let while_running = played.session.elapsed_time();
        played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));

        // Assert
        assert_eq!((at_first_pause, while_running), (None, None), "case: {case}");
        assert!(played.session.elapsed_time().is_some(), "case: {case}");
    }
}

/// Covers DEBUGRUN-042: a pause that no step or Continue came before has no time, also when an earlier one had one.
#[test]
fn elapsed_time_when_the_program_pauses_without_being_let_run_should_be_none() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    played.run(|session| session.step(DebugStepKind::Over)).expect("a paused program can take a step");
    played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });
    played.report(paused(PauseReason::Step, Some(MAIN_THREAD)));
    let after_the_step = played.session.elapsed_time();

    // Act
    played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));

    // Assert
    assert!(after_the_step.is_some());
    assert_eq!(played.session.elapsed_time(), None);
}

/// Covers DEBUGRUN-042: a step or Continue that the debugger refuses leaves the time of the pause as it was, and does not count for a later pause.
#[test]
fn elapsed_time_when_the_debugger_refuses_should_stay_that_of_the_pause() {
    // Arrange
    let commands: [(&str, SessionCommand); 2] = [("step", |session| session.step(DebugStepKind::Out)), ("continue", DebugSession::resume)];
    for (case, command) in commands {
        let mut played = PlayedSession::start_paused().expect("the program is paused");
        played.run(|session| session.step(DebugStepKind::Over)).expect("a paused program can take a step");
        played.answer_next().expect("the debugger takes the step");
        played.report(paused(PauseReason::Step, Some(MAIN_THREAD)));
        played.list_frames(&json!([])).expect("the debugger lists the frames");
        let before = played.session.elapsed_time();

        // Act
        played.run(command).expect("a paused program can go on");
        played.refuse_next("the thread is not in managed code").expect("the debugger refuses");
        let after_the_refusal = played.session.elapsed_time();
        played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));

        // Assert
        assert!(before.is_some(), "case: {case}");
        assert_eq!(after_the_refusal, before, "case: {case}");
        assert_eq!(played.session.elapsed_time(), None, "case: {case}");
    }
}

/// Returns the frame of the method `name` at `line` of `Cart.cs`, as the protocol writes it.
fn frame_json(id: i64, name: &str, line: u32) -> Value {
    json!({"id": id, "name": name, "line": line, "column": 9, "endLine": line, "endColumn": 30, "moduleId": "m", "source": {"name": "Cart.cs", "path": "shop/Cart.cs"}})
}

/// Returns the frame that [`frame_json`] writes.
fn frame(id: i64, name: &str, line: u32) -> CallFrame {
    CallFrame {
        id: CallFrameId::new(id),
        name: name.to_owned(),
        source: Some(SourceFile { name: "Cart.cs".to_owned(), path: "shop/Cart.cs".to_owned() }),
        line,
        column: 9,
        end_line: line,
        end_column: 30,
        module_id: "m".to_owned(),
    }
}

/// Covers DEBUGRUN-050 and DEBUGRUN-056: a pause makes the session ask for the newest frames of the thread that paused, and for no more than the limit;
/// until the debugger has answered, the frames are not known.
#[test]
fn handle_event_when_the_program_pauses_should_ask_for_the_newest_frames_of_the_thread_that_paused() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");

    // Act
    played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    let asked = played.receive().map(|(_, request)| request);

    // Assert
    assert_eq!(asked, Some(AdapterRequest::StackTrace { thread_id: MAIN_THREAD, first_frame: 0, frame_limit: LISTED_FRAME_LIMIT }));
    assert_eq!(played.session.frames(), &PausedFrames::Unknown);
    assert_eq!(played.pending.len(), 1);
}

/// Covers DEBUGRUN-050 and DEBUGRUN-056: the frames that the debugger lists are kept, the newest first, with how many there are, and the session says
/// that they changed.
#[test]
fn handle_answer_when_the_debugger_lists_the_frames_should_keep_them_and_say_that_they_changed() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    let (sequence, request) = played.receive().expect("the session asks for the frames");
    let events_before = played.events.len();
    let listed = json!({"stackFrames": [frame_json(10, "Shop.App.Cart.Total()", 22), frame_json(11, "Shop.App.Program.Main()", 9)], "totalFrames": 5000});

    // Act
    let answered = played.answer(sequence, &request, &listed);

    // Assert
    assert_eq!(answered, Some(()));
    let frames = vec![frame(10, "Shop.App.Cart.Total()", 22), frame(11, "Shop.App.Program.Main()", 9)];
    assert_eq!(played.session.frames(), &PausedFrames::Listed { frames, total_count: Some(5000) });
    assert_eq!(played.events.get(events_before..), Some([DebugSessionEvent::FramesChanged].as_slice()));
    assert_eq!(played.session.state(), &paused_state(PauseReason::Breakpoint, Some(MAIN_THREAD)));
}

/// Covers DEBUGRUN-110: a path of 4,096 characters is kept, however many bytes they take, and of a longer one neither the path nor the name, which is its end.
/// The frame still has a source.
#[test]
fn handle_answer_when_a_path_is_too_long_to_be_one_should_keep_nothing_of_it() {
    for (length, is_kept) in [(4_096, true), (4_097, false)] {
        // Arrange
        let mut played = PlayedSession::start_running().expect("the program runs");
        played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
        let (sequence, request) = played.receive().expect("the session asks for the frames");
        let source = SourceFile { name: "Cart.cs".to_owned(), path: "\u{e9}".repeat(length) };
        let mut written = frame_json(10, "Shop.App.Cart.Total()", 22);
        written["source"] = json!({"name": source.name, "path": source.path});

        // Act
        let answered = played.answer(sequence, &request, &json!({"stackFrames": [written], "totalFrames": 1}));

        // Assert
        assert_eq!(answered, Some(()), "{length} characters");
        let expected = if is_kept { source } else { SourceFile { name: String::new(), path: String::new() } };
        let frames = vec![CallFrame { source: Some(expected), ..frame(10, "Shop.App.Cart.Total()", 22) }];
        assert_eq!(played.session.frames(), &PausedFrames::Listed { frames, total_count: Some(1) }, "{length} characters");
    }
}

/// Covers DEBUGRUN-050: frames that the debugger lists for an earlier pause say nothing about the present one, so they are dropped.
#[test]
fn handle_answer_when_the_frames_belong_to_an_earlier_pause_should_drop_them() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    let (first_sequence, first_request) = played.receive().expect("the session asks for the frames of the first pause");
    played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });
    played.report(paused(PauseReason::Step, Some(MAIN_THREAD)));
    let (second_sequence, second_request) = played.receive().expect("the session asks for the frames of the second pause");

    // Act
    let first = played.answer(first_sequence, &first_request, &json!({"stackFrames": [frame_json(10, "Shop.App.Cart.Total()", 22)], "totalFrames": 1}));
    let after_first = played.session.frames().clone();
    let second = played.answer(second_sequence, &second_request, &json!({"stackFrames": [frame_json(20, "Shop.App.Program.Main()", 9)], "totalFrames": 1}));

    // Assert
    assert_eq!((first, second), (Some(()), Some(())));
    assert_eq!(after_first, PausedFrames::Unknown);
    assert_eq!(played.session.frames(), &PausedFrames::Listed { frames: vec![frame(20, "Shop.App.Program.Main()", 9)], total_count: Some(1) });
}

/// Covers DEBUGRUN-043 and DEBUGRUN-055: when the program runs on or the session ends, the frames are forgotten, and the session says so.
#[test]
fn handle_event_when_the_program_runs_on_or_the_session_ends_should_forget_the_frames() {
    // Arrange
    let mut resumed = PlayedSession::start_running().expect("the program runs");
    let mut stopped = PlayedSession::start_running().expect("the program runs");
    for played in [&mut resumed, &mut stopped] {
        played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
        played.list_frames(&json!([frame_json(10, "Shop.App.Cart.Total()", 22)])).expect("the session asks for the frames");
    }
    let (resumed_before, stopped_before) = (resumed.events.len(), stopped.events.len());
    let were_listed = [&resumed, &stopped].map(|played| matches!(played.session.frames(), PausedFrames::Listed { .. }));

    // Act
    resumed.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });
    let step = stopped.session.stop();
    stopped.take(step);

    // Assert
    assert_eq!(were_listed, [true, true]);
    assert_eq!((resumed.session.frames(), stopped.session.frames()), (&PausedFrames::Unknown, &PausedFrames::Unknown));
    let has_said_so = |events: Option<&[DebugSessionEvent]>| events.is_some_and(|events| events.contains(&DebugSessionEvent::FramesChanged));
    assert_eq!((has_said_so(resumed.events.get(resumed_before..)), has_said_so(stopped.events.get(stopped_before..))), (true, true));
}

/// Covers DEBUGRUN-056 and AGENTS.md rule 30: when the debugger refuses to list the frames, the session stays paused and keeps the debugger's words in
/// place of the frames.
#[test]
fn handle_answer_when_the_debugger_refuses_to_list_the_frames_should_keep_why() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    played.report(paused(PauseReason::Requested, Some(MAIN_THREAD)));

    // Act
    let refused = played.refuse_next("the thread is in native code");

    // Assert
    assert_eq!(refused, Some(AdapterRequest::StackTrace { thread_id: MAIN_THREAD, first_frame: 0, frame_limit: LISTED_FRAME_LIMIT }));
    let is_kept = matches!(played.session.frames(), PausedFrames::Refused { reason } if reason.contains("the thread is in native code"));
    assert!(is_kept, "frames: {:?}", played.session.frames());
    assert_eq!(played.session.state(), &paused_state(PauseReason::Requested, Some(MAIN_THREAD)));
    assert_eq!(played.events.last(), Some(&DebugSessionEvent::FramesChanged));
}

/// Covers DEBUGRUN-050 and DEBUGRUN-056: a pause whose thread the debugger did not tell asks for the frames of a thread that it told before; without any,
/// nothing is asked, and the reason stands in place of the frames.
#[test]
fn handle_event_when_the_pause_names_no_thread_should_ask_for_the_frames_of_a_known_thread_or_ask_nothing() {
    // Arrange
    let mut with_thread = PlayedSession::start_running().expect("the program runs");
    let mut without_thread = PlayedSession::start_running().expect("the program runs");
    without_thread.report(DebugAdapterEvent::ThreadExited { thread_id: MAIN_THREAD });

    // Act
    with_thread.report(paused(PauseReason::Requested, None));
    without_thread.report(paused(PauseReason::Requested, None));
    let asked = with_thread.receive().map(|(_, request)| request);

    // Assert
    assert_eq!(asked, Some(AdapterRequest::StackTrace { thread_id: MAIN_THREAD, first_frame: 0, frame_limit: LISTED_FRAME_LIMIT }));
    assert_eq!((without_thread.pending.len(), without_thread.session.frames()), (0, &PausedFrames::Refused { reason: NO_THREAD_REASON.to_owned() }));
}

/// Covers DEBUGRUN-026: an answer that was too long fails only what it was asked for, as a refusal does, with the reason and without a word of the answer. The
/// program stays paused.
#[test]
fn handle_answer_when_the_answer_was_too_long_should_say_so_and_go_on() {
    // Arrange
    let words = "a".repeat(usize::try_from(MAXIMUM_MESSAGE_LENGTH).unwrap_or(usize::MAX));
    let locals = VariableSetId::from_reference(7).expect("a set has a number above zero");
    let mut played = PlayedSession::start_running().expect("the program runs");
    played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));

    // Act
    let asked_frames = played.refuse_next(&words);
    let frames = played.session.frames().clone();
    let asking = [played.run(|session| session.list_variables(locals, 0, 100)), played.run(DebugSession::resume)];
    // Letting the program run on cancels the question about the variables first, so only the command is still to be answered.
    let requests: Vec<Option<AdapterRequest>> = (0..2).map(|_| played.receive().map(|(_, request)| request)).collect();
    let cancelled = played.deliver();
    let resumed = played.refuse_next(&words);

    // Assert
    assert!(matches!(asked_frames, Some(AdapterRequest::StackTrace { .. })), "{asked_frames:?}");
    assert!(matches!(&frames, PausedFrames::Refused { reason } if reason.contains("too long") && !reason.contains("aaa")), "{frames:?}");
    assert_eq!((asking, cancelled), ([Ok(()), Ok(())], Some(())));
    assert!(matches!(requests.as_slice(), [Some(AdapterRequest::Variables { .. }), Some(AdapterRequest::Cancel { .. })]), "{requests:?}");
    assert_eq!(resumed, Some(AdapterRequest::Resume { thread_id: MAIN_THREAD }));
    assert_eq!((played.session.state(), played.session.is_resuming()), (&paused_state(PauseReason::Breakpoint, Some(MAIN_THREAD)), false));
}

/// Covers DEBUGRUN-026: that the debugger sent something that was too long is told once in a session, and nothing else follows from it.
#[test]
fn handle_event_when_messages_were_left_out_should_say_so_once() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program pauses");
    let events_before = played.events.len();

    // Act
    played.report(DebugAdapterEvent::MessageLeftOut { length: 17_000_000, event: LeftOutEvent::Other });
    played.report(DebugAdapterEvent::MessageLeftOut { length: 18_000_000, event: LeftOutEvent::Other });

    // Assert
    assert_eq!(played.events.get(events_before..), Some([DebugSessionEvent::MessageLeftOut { length: 17_000_000 }].as_slice()));
    assert_eq!((played.session.state(), played.pending.len()), (&paused_state(PauseReason::Breakpoint, Some(MAIN_THREAD)), 0));
}

/// Covers DEBUGRUN-026: that a message was nested too deeply is told as well, once with those that were too long, and its name counts as theirs does.
#[test]
fn handle_event_when_a_message_was_nested_too_deeply_should_say_so_once_and_take_its_name() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    let events_before = played.events.len();

    // Act
    played.report(DebugAdapterEvent::DeepMessageLeftOut { event: LeftOutEvent::Other });
    played.report(DebugAdapterEvent::MessageLeftOut { length: 17_000_000, event: LeftOutEvent::Other });
    let told = played.events.get(events_before..).map(<[_]>::to_vec);
    played.report(DebugAdapterEvent::DeepMessageLeftOut { event: LeftOutEvent::Paused });

    // Assert
    assert_eq!(told, Some(vec![DebugSessionEvent::DeepMessageLeftOut]));
    assert!(matches!(played.session.state(), DebugSessionState::Paused { reason: PauseReason::Unknown, .. }), "{:?}", played.session.state());
}

/// Covers DEBUGRUN-026 with DEBUGRUN-056: a pause whose message was too long is a pause without a reason and without a thread. The frames of a known thread
/// are asked for, and the program can take a step from there and run on.
#[test]
fn handle_event_when_a_pause_was_left_out_should_be_paused_and_able_to_go_on() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");

    // Act
    played.report(left_out(LeftOutEvent::Paused));
    let state = played.session.state().clone();
    let asked = played.list_frames(&json!([frame_json(10, "Shop.App.Cart.Total()", 22)]));
    let frames = played.session.frames().clone();
    let stepping = played.run(|session| session.step(DebugStepKind::Over));
    let stepped = played.answer_next();
    let has_run_on = played.session.state() == &DebugSessionState::Running;
    played.report(left_out(LeftOutEvent::Paused));
    let asked_again = played.list_frames(&json!([]));
    let resuming = played.run(DebugSession::resume);
    let resumed = played.answer_next();

    // Assert
    assert_eq!(state, paused_state(PauseReason::Unknown, None));
    assert_eq!(asked, Some(AdapterRequest::StackTrace { thread_id: MAIN_THREAD, first_frame: 0, frame_limit: LISTED_FRAME_LIMIT }));
    assert!(matches!(&frames, PausedFrames::Listed { frames, .. } if frames.len() == 1), "{frames:?}");
    assert_eq!((stepping, has_run_on, resuming), (Ok(()), true, Ok(())));
    assert!(asked_again.is_some() && matches!(stepped, Some(AdapterRequest::StepOver { thread_id: MAIN_THREAD })), "{stepped:?}");
    assert_eq!(resumed, Some(AdapterRequest::Resume { thread_id: MAIN_THREAD }));
    assert_eq!((played.session.state(), played.session.pause_count()), (&DebugSessionState::Running, 2));
    let told_count = played.events.iter().filter(|event| matches!(event, DebugSessionEvent::MessageLeftOut { .. })).count();
    assert_eq!(told_count, 1, "{:?}", played.events);
}

/// Covers DEBUGRUN-026 with DEBUGRUN-056: when no thread is known either, the pause says so in place of the frames, and Stop Debugging ends the session.
#[test]
fn handle_event_when_a_pause_was_left_out_and_no_thread_is_known_should_say_so() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    played.report(DebugAdapterEvent::ThreadExited { thread_id: MAIN_THREAD });

    // Act
    played.report(left_out(LeftOutEvent::Paused));
    let told = (played.session.state().clone(), played.session.frames().clone());
    let stopping = played.session.stop();
    played.take(stopping);

    // Assert
    assert_eq!(told, (paused_state(PauseReason::Unknown, None), PausedFrames::Refused { reason: NO_THREAD_REASON.to_owned() }));
    assert_eq!((played.pending.len(), played.session.state()), (0, &DebugSessionState::Ended(DebugSessionEnd::Stopped)));
}

/// Covers DEBUGRUN-026: when the message that the program runs on was too long, the program runs on all the same.
#[test]
fn handle_event_when_the_running_on_was_left_out_should_be_running() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program pauses");

    // Act
    played.report(left_out(LeftOutEvent::Resumed));

    // Assert
    assert_eq!((played.session.state(), played.session.frames()), (&DebugSessionState::Running, &PausedFrames::Unknown));
}

/// Covers DEBUGRUN-026: when the message of the end or of the exit code was too long, the program has ended by itself. A code that was left out is told as
/// none and never as 0, also when the debugger ends without saying that debugging is over.
#[test]
fn handle_event_when_the_end_was_left_out_should_end_the_session_as_exited() {
    let gone = || DebugAdapterEvent::AdapterStopped { reason: "the debugger exited".to_owned() };
    let cases = [
        ("the end after a code", vec![DebugAdapterEvent::Exited { exit_code: 3 }, left_out(LeftOutEvent::Terminated)], Some(3)),
        ("the end without a code", vec![left_out(LeftOutEvent::Terminated)], None),
        ("the code", vec![left_out(LeftOutEvent::Exited), DebugAdapterEvent::Terminated], None),
        ("the code, and the debugger ends", vec![left_out(LeftOutEvent::Exited), gone()], None),
    ];

    for (case, events, exit_code) in cases {
        // Arrange
        let mut played = PlayedSession::start_running().expect("the program runs");

        // Act
        for event in events {
            played.report(event);
        }

        // Assert
        assert_eq!(played.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code }), "case: {case}");
    }
}

/// Covers DEBUGRUN-026 with DEBUGRUN-063: after a pause without a reason, which may have been at an exception that nothing handles, the 0 that the pinned
/// debugger tells then is not passed on. Any other code is, and so is a 0 after another pause.
#[test]
fn handle_event_when_the_program_ends_after_a_pause_without_a_reason_should_not_tell_0() {
    for (is_paused_again, told_code, expected) in [(false, 0, None), (false, 3, Some(3)), (true, 0, Some(0))] {
        // Arrange
        let mut played = PlayedSession::start_running().expect("the program runs");
        played.report(left_out(LeftOutEvent::Paused));
        if is_paused_again {
            played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
        }

        // Act
        played.report(DebugAdapterEvent::Resumed { thread_id: None });
        played.report(DebugAdapterEvent::Exited { exit_code: told_code });
        played.report(DebugAdapterEvent::Terminated);

        // Assert
        let end = DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: expected });
        assert_eq!(played.session.state(), &end, "paused again: {is_paused_again}, code: {told_code}");
    }
}

/// Covers DEBUGRUN-120 with DEBUGRUN-027 and VARIABLES-061: what was asked about variables is cancelled before the debugger is told the place, as before
/// Continue, and when the debugger refuses to run on, whoever asked learns that it can be asked again.
#[test]
fn run_to_when_variables_were_asked_for_should_cancel_them_before_everything_else() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program pauses");
    let locals = VariableSetId::from_reference(7).expect("a set has a number above zero");
    let destination = RunDestination { source: SourceFile { name: "Cart.cs".to_owned(), path: "shop/Cart.cs".to_owned() }, line: 30, is_forced: false };

    // Act
    let asking = played.run(|session| session.list_variables(locals, 0, 100));
    let running = played.run(|session| session.run_to(destination));
    let requests: Vec<&'static str> = (0..3).filter_map(|_| played.receive()).map(|(_, request)| request.command()).collect();
    let resumed = played.receive();
    let refused = resumed.as_ref().and_then(|(sequence, request)| played.process.refuse(*sequence, request.command(), "not now").ok());
    // The oldest answer is that of the variables, the next one that of the place, which stays open.
    let cancelled = played.deliver();
    played.pending.pop_front();
    let taken = played.deliver();

    // Assert
    assert_eq!((asking, running), (Ok(()), Ok(())));
    assert_eq!(requests, ["variables", "cancel", "setBreakpoints"]);
    assert!(matches!(resumed, Some((_, AdapterRequest::Resume { .. }))), "{resumed:?}");
    assert_eq!((refused, cancelled, taken), (Some(()), Some(()), Some(())));
    assert!(played.events.contains(&DebugSessionEvent::VariablesCancelled), "{:?}", played.events);
}

/// Covers DEBUGRUN-056: when the debugger tells of a thread during a pause of which no thread was known, the frames of that thread are asked for, once. Until
/// they come the frames are not known, and the session says each time that they changed.
#[test]
fn handle_event_when_a_thread_becomes_known_during_the_pause_should_ask_for_its_frames_once() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    played.report(DebugAdapterEvent::ThreadExited { thread_id: MAIN_THREAD });
    played.report(paused(PauseReason::Breakpoint, None));
    let events_before = played.events.len();

    // Act
    played.report(DebugAdapterEvent::ThreadStarted { thread_id: OTHER_THREAD });
    let while_asked = played.session.frames().clone();
    played.report(DebugAdapterEvent::ThreadStarted { thread_id: MAIN_THREAD });
    let asked = played.list_frames(&json!([frame_json(10, "Shop.App.Cart.Total()", 22)]));

    // Assert
    assert_eq!(asked, Some(AdapterRequest::StackTrace { thread_id: OTHER_THREAD, first_frame: 0, frame_limit: LISTED_FRAME_LIMIT }));
    assert_eq!((while_asked, played.pending.len()), (PausedFrames::Unknown, 0));
    assert_eq!(played.session.frames(), &PausedFrames::Listed { frames: vec![frame(10, "Shop.App.Cart.Total()", 22)], total_count: Some(1) });
    assert_eq!(played.events.get(events_before..), Some([DebugSessionEvent::FramesChanged, DebugSessionEvent::FramesChanged].as_slice()));
    assert_eq!(played.session.state(), &paused_state(PauseReason::Breakpoint, None));
}

/// Covers DEBUGRUN-056: once the program has run on, a thread that starts asks for no frames, and nothing is said about the pause any more.
#[test]
fn handle_event_when_a_thread_becomes_known_after_the_pause_should_ask_for_nothing() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    played.report(DebugAdapterEvent::ThreadExited { thread_id: MAIN_THREAD });
    played.report(paused(PauseReason::Requested, None));

    // Act
    played.report(DebugAdapterEvent::Resumed { thread_id: None });
    played.report(DebugAdapterEvent::ThreadStarted { thread_id: MAIN_THREAD });

    // Assert
    assert_eq!((played.pending.len(), played.session.frames()), (0, &PausedFrames::Unknown));
}

#[test]
fn fmt_when_called_should_show_the_state_and_not_everything() {
    // Arrange
    let played = PlayedSession::start_running().expect("the program runs");

    // Act
    let shown = format!("{:?}", played.session);

    // Assert
    assert!(shown.contains("Running") && shown.contains("20976"), "shown: {shown}");
}

/// Returns the source file `Cart.cs` of the shop.
fn cart() -> SourceFile {
    SourceFile { name: "Cart.cs".to_owned(), path: "shop/Cart.cs".to_owned() }
}

/// Returns the request that tells the debugger the breakpoints on `lines` of [`cart`].
fn set_cart_breakpoints(lines: &[u32]) -> AdapterRequest {
    AdapterRequest::SetBreakpoints { source: cart(), breakpoints: lines.iter().map(|line| BreakpointLine { line: *line, condition: None }).collect() }
}

/// Returns what the session knows of the breakpoints of [`cart`].
fn cart_breakpoints(played: &PlayedSession) -> Vec<SessionBreakpoint> {
    played.session.breakpoints_of("shop/Cart.cs").to_vec()
}

/// Covers BREAKPOINT-004: breakpoints that are set before the debugger is ready are told to it as soon as it is, and before it is told that nothing
/// more is to be set, so that the program cannot run past them.
#[test]
fn set_breakpoints_when_the_debugger_is_not_ready_yet_should_tell_them_before_the_program_starts() {
    // Arrange
    let mut played = PlayedSession::start().expect("the session starts its debugger");

    // Act
    let step = played.session.set_breakpoints(cart(), plain_breakpoints([22, 9]));
    let asked_at_once = step.pending.len();
    played.take(step);
    let opened = played.answer_next();
    let launched = played.answer_next();
    played.report(DebugAdapterEvent::Initialized);
    let told = played.receive().map(|(_, request)| request);
    let then = played.receive().map(|(_, request)| request);

    // Assert
    assert_eq!(asked_at_once, 0);
    assert!(matches!((opened, launched), (Some(AdapterRequest::Initialize { .. }), Some(AdapterRequest::Launch(_)))), "the program is handed over");
    assert_eq!((told, then), (Some(set_cart_breakpoints(&[22, 9])), Some(AdapterRequest::ConfigurationDone)));
    let unknown = |line: u32| SessionBreakpoint { line, binding: BreakpointBinding::Unknown };
    assert_eq!(cart_breakpoints(&played), [unknown(22), unknown(9)]);
}

/// Covers BREAKPOINT-004 and BREAKPOINT-013: breakpoints that are set during a session are told to the debugger at once, and what it says about each is
/// kept: where it is bound, or why it is not.
#[test]
fn set_breakpoints_when_the_program_runs_should_tell_them_at_once_and_keep_what_the_debugger_says() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    let events_before = played.events.len();

    // Act
    let step = played.session.set_breakpoints(cart(), plain_breakpoints([22, 28, 400]));
    played.take(step);
    let (sequence, request) = played.receive().expect("the session tells the debugger");
    let source = json!({"name": "Cart.cs", "path": "shop/Cart.cs"});
    let said = json!({"breakpoints": [
        {"id": 1, "line": 22, "endLine": 22, "verified": true, "source": source},
        {"id": 2, "line": 32, "endLine": 32, "verified": true, "source": source},
        {"id": 3, "line": 400, "verified": false, "message": "No code is at this line."}
    ]});
    let answered = played.answer(sequence, &request, &said);

    // Assert
    assert_eq!((request, answered), (set_cart_breakpoints(&[22, 28, 400]), Some(())));
    let expected = [
        SessionBreakpoint { line: 22, binding: BreakpointBinding::Bound { line: 22 } },
        SessionBreakpoint { line: 28, binding: BreakpointBinding::Bound { line: 32 } },
        SessionBreakpoint { line: 400, binding: BreakpointBinding::NotBound { reason: "No code is at this line.".to_owned() } },
    ];
    assert_eq!(cart_breakpoints(&played), expected);
    assert_eq!(played.events.get(events_before..), Some([DebugSessionEvent::BreakpointsChanged, DebugSessionEvent::BreakpointsChanged].as_slice()));
    let files: Vec<(&SourceFile, &[SessionBreakpoint])> = played.session.breakpoints().collect();
    assert_eq!(files, [(&cart(), expected.as_slice())]);
}

/// Covers BREAKPOINT-013: when the debugger says later that the code of a breakpoint was loaded, or that it dropped one, the session follows by the
/// debugger's identifier of the breakpoint.
#[test]
fn handle_event_when_the_debugger_says_that_a_breakpoint_changed_should_follow_it() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    let step = played.session.set_breakpoints(cart(), plain_breakpoints([22, 9]));
    played.take(step);
    let (sequence, request) = played.receive().expect("the session tells the debugger");
    let waiting = "The breakpoint is pending and will be resolved when debugging starts.";
    let said =
        json!({"breakpoints": [{"id": 5, "line": 22, "verified": false, "message": waiting}, {"id": 6, "line": 9, "verified": false, "message": waiting}]});
    played.answer(sequence, &request, &said).expect("the debugger answers");
    let status =
        |id: i64, line: u32, is_bound: bool| BreakpointStatus { id: AdapterBreakpointId::new(id), line, is_bound, message: None, end_line: None, source: None };
    let events_before = played.events.len();

    // Act
    played.report(DebugAdapterEvent::BreakpointChanged { status: status(6, 10, true) });
    played.report(DebugAdapterEvent::BreakpointRemoved { status: status(5, 22, false) });
    played.report(DebugAdapterEvent::BreakpointChanged { status: status(77, 1, true) });

    // Assert
    let breakpoints = cart_breakpoints(&played);
    assert_eq!(breakpoints.get(1), Some(&SessionBreakpoint { line: 9, binding: BreakpointBinding::Bound { line: 10 } }));
    let is_dropped =
        matches!(breakpoints.first(), Some(SessionBreakpoint { line: 22, binding: BreakpointBinding::NotBound { reason } }) if reason.contains("dropped"));
    assert!(is_dropped, "breakpoints: {breakpoints:?}");
    assert_eq!(played.events.get(events_before..), Some([DebugSessionEvent::BreakpointsChanged, DebugSessionEvent::BreakpointsChanged].as_slice()));
}

/// Covers BREAKPOINT-070: a file has another number after its breakpoints were set and after everything the debugger said of them, and keeps it when the
/// debugger speaks of another file or of a breakpoint that is not known.
#[test]
fn breakpoint_changes_when_the_debugger_tells_of_a_breakpoint_should_number_that_file_anew() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    let basket = SourceFile { name: "Basket.cs".to_owned(), path: "shop/Basket.cs".to_owned() };
    let numbers = |of: &PlayedSession| -> BTreeMap<String, u64> { of.session.breakpoint_changes().map(|(path, number)| (path.to_owned(), number)).collect() };
    let status = |id: i64| BreakpointStatus { id: AdapterBreakpointId::new(id), line: 10, is_bound: true, message: None, end_line: None, source: None };
    let changed = |before: &BTreeMap<String, u64>, after: &BTreeMap<String, u64>| -> Vec<String> {
        after.iter().filter(|(path, number)| before.get(*path) != Some(*number)).map(|(path, _)| path.clone()).collect()
    };

    // Act
    for (source, id) in [(cart(), 1), (basket, 2)] {
        let set = played.session.set_breakpoints(source, plain_breakpoints([9]));
        played.take(set);
        played.answer_breakpoints(&json!([{"id": id, "line": 9, "verified": false, "message": "The code is not loaded."}])).expect("the debugger answers");
    }
    let both = numbers(&played);
    played.report(DebugAdapterEvent::BreakpointChanged { status: status(1) });
    let after_first = numbers(&played);
    played.report(DebugAdapterEvent::BreakpointChanged { status: status(77) });
    let after_unknown = numbers(&played);
    let cleared = played.session.set_breakpoints(cart(), Vec::new());
    played.take(cleared);

    // Assert
    assert_eq!(both.keys().collect::<Vec<_>>(), ["shop/Basket.cs", "shop/Cart.cs"]);
    assert_eq!(changed(&both, &after_first), ["shop/Cart.cs"]);
    assert_eq!(after_first, after_unknown);
    assert_eq!(numbers(&played).keys().collect::<Vec<_>>(), ["shop/Basket.cs"]);
}

/// Covers BREAKPOINT-013: what is known of one line is that of its breakpoint, and nothing for a line or a file without one.
#[test]
fn breakpoint_on_when_a_line_has_a_breakpoint_should_return_what_is_known_of_it() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    let set = played.session.set_breakpoints(cart(), plain_breakpoints([22, 9]));
    played.take(set);
    let said = json!([{"id": 1, "line": 22, "verified": false, "message": "The code is not loaded."}, {"id": 2, "line": 10, "verified": true}]);

    // Act
    played.answer_breakpoints(&said).expect("the debugger answers");

    // Assert
    let bound = SessionBreakpoint { line: 9, binding: BreakpointBinding::Bound { line: 10 } };
    assert_eq!(played.session.breakpoint_on("shop/Cart.cs", 9), Some(&bound));
    assert_eq!(played.session.breakpoint_on("shop/Cart.cs", 10), None);
    assert_eq!(played.session.breakpoint_on("shop/Basket.cs", 9), None);
}

/// Covers BREAKPOINT-004: when the breakpoints of a file are set again before the debugger has answered, its answer to the earlier ones is dropped, and
/// a file without breakpoints is forgotten once the debugger was told.
#[test]
fn set_breakpoints_when_they_are_set_again_should_drop_the_answer_to_the_earlier_ones() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    let first = played.session.set_breakpoints(cart(), plain_breakpoints([22]));
    played.take(first);
    let (first_sequence, first_request) = played.receive().expect("the session tells the debugger");
    let second = played.session.set_breakpoints(cart(), plain_breakpoints([9]));
    played.take(second);
    let (second_sequence, second_request) = played.receive().expect("the session tells the debugger again");
    let source = json!({"name": "Cart.cs", "path": "shop/Cart.cs"});

    // Act
    let early =
        played.answer(first_sequence, &first_request, &json!({"breakpoints": [{"id": 1, "line": 22, "endLine": 22, "verified": true, "source": source}]}));
    let after_early = cart_breakpoints(&played);
    let late =
        played.answer(second_sequence, &second_request, &json!({"breakpoints": [{"id": 2, "line": 9, "endLine": 9, "verified": true, "source": source}]}));
    let after_late = cart_breakpoints(&played);
    let none = played.session.set_breakpoints(cart(), Vec::new());
    played.take(none);
    let cleared = played.answer_breakpoints(&json!([]));

    // Assert
    assert_eq!((early, late), (Some(()), Some(())));
    assert_eq!(after_early, [SessionBreakpoint { line: 9, binding: BreakpointBinding::Unknown }]);
    assert_eq!(after_late, [SessionBreakpoint { line: 9, binding: BreakpointBinding::Bound { line: 9 } }]);
    assert_eq!(cleared, Some(set_cart_breakpoints(&[])));
    assert_eq!(played.session.breakpoints().count(), 0);
}

/// Covers BREAKPOINT-013 and AGENTS.md rule 30: when the debugger refuses the breakpoints of a file, or answers for another number of them than it was
/// told, none of them counts as bound, and each says why.
#[test]
fn handle_answer_when_the_debugger_does_not_take_the_breakpoints_should_keep_them_as_not_bound_with_the_reason() {
    // Arrange
    let mut refused = PlayedSession::start_running().expect("the program runs");
    let mut miscounted = PlayedSession::start_running().expect("the program runs");
    for played in [&mut refused, &mut miscounted] {
        let step = played.session.set_breakpoints(cart(), plain_breakpoints([22, 9]));
        played.take(step);
    }

    // Act
    let refusal = refused.refuse_next("the source file is not part of the program");
    let answer = miscounted.answer_breakpoints(&json!([{"id": 1, "line": 22, "verified": true}]));

    // Assert
    assert_eq!((refusal, answer), (Some(set_cart_breakpoints(&[22, 9])), Some(set_cart_breakpoints(&[22, 9]))));
    for (played, expected) in [(&refused, "the source file is not part of the program"), (&miscounted, "1")] {
        let breakpoints = cart_breakpoints(played);
        let are_not_bound = breakpoints.len() == 2
            && breakpoints.iter().all(|breakpoint| matches!(&breakpoint.binding, BreakpointBinding::NotBound { reason } if reason.contains(expected)));
        assert!(are_not_bound, "expected: {expected}, breakpoints: {breakpoints:?}");
        assert_eq!(played.session.state(), &DebugSessionState::Running);
    }
}

/// Covers BREAKPOINT-004: once the session has ended, nothing is told to the debugger any more, and nothing is known of breakpoints.
#[test]
fn set_breakpoints_when_the_session_has_ended_should_do_nothing() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    let set = played.session.set_breakpoints(cart(), plain_breakpoints([22]));
    played.take(set);
    let stopped = played.session.stop();
    let has_said_so = stopped.events.contains(&DebugSessionEvent::BreakpointsChanged);
    played.take(stopped);
    let waiting_before = played.pending.len();

    // Act
    let step = played.session.set_breakpoints(cart(), plain_breakpoints([9]));
    let happened = step.events.len();
    played.take(step);

    // Assert
    assert_eq!((played.pending.len(), happened), (waiting_before, 0));
    assert!(has_said_so, "the end of the session says that nothing is known of breakpoints any more");
    assert_eq!(played.session.breakpoints().count(), 0);
}

/// Covers BREAKPOINT-013: an answer and an event may come in either order. When the debugger says that a breakpoint is bound before the session has the
/// answer that tells the breakpoint's identifier, the later word holds once the answer is there; and what it said of an identifier that no answer
/// tells is forgotten.
#[test]
fn handle_event_when_a_breakpoint_changes_before_the_answer_that_names_it_should_keep_the_later_word() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    let step = played.session.set_breakpoints(cart(), plain_breakpoints([22, 9]));
    played.take(step);
    let (sequence, request) = played.receive().expect("the session tells the debugger");
    let status = |id: i64, line: u32| BreakpointStatus { id: AdapterBreakpointId::new(id), line, is_bound: true, message: None, end_line: None, source: None };
    let waiting = "The breakpoint is pending and will be resolved when debugging starts.";
    let said =
        json!({"breakpoints": [{"id": 5, "line": 22, "verified": false, "message": waiting}, {"id": 6, "line": 9, "verified": false, "message": waiting}]});

    // Act
    played.report(DebugAdapterEvent::BreakpointChanged { status: status(6, 9) });
    played.report(DebugAdapterEvent::BreakpointChanged { status: status(6, 10) });
    played.report(DebugAdapterEvent::BreakpointChanged { status: status(77, 1) });
    let before_the_answer = cart_breakpoints(&played);
    let answered = played.answer(sequence, &request, &said);
    let after_the_answer = cart_breakpoints(&played);
    let again = played.session.set_breakpoints(cart(), plain_breakpoints([1]));
    played.take(again);
    let told_again = played.answer_breakpoints(&json!([{"id": 77, "line": 1, "verified": false, "message": waiting}]));

    // Assert
    assert_eq!((answered, told_again), (Some(()), Some(set_cart_breakpoints(&[1]))));
    let unknown = |line: u32| SessionBreakpoint { line, binding: BreakpointBinding::Unknown };
    assert_eq!(before_the_answer, [unknown(22), unknown(9)]);
    let expected = [
        SessionBreakpoint { line: 22, binding: BreakpointBinding::NotBound { reason: waiting.to_owned() } },
        SessionBreakpoint { line: 9, binding: BreakpointBinding::Bound { line: 10 } },
    ];
    assert_eq!(after_the_answer, expected);
    assert_eq!(cart_breakpoints(&played), [SessionBreakpoint { line: 1, binding: BreakpointBinding::NotBound { reason: waiting.to_owned() } }]);
}

/// Returns the set of variables that the debugger names with `reference`, which must not be zero.
fn variable_set(reference: u32) -> VariableSetId {
    VariableSetId::from_reference(reference).expect("a reference that is not zero names a set")
}

/// Covers VARIABLES-010: the scopes of a frame are asked of the debugger while the program is paused, and handed on as it gives them.
#[test]
fn list_scopes_when_the_program_is_paused_should_ask_the_debugger_and_hand_on_its_scopes() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    let frame_id = CallFrameId::new(10);

    // Act
    let asked = played.run(|session| session.list_scopes(frame_id));
    let (sequence, request) = played.receive().expect("the session asks the debugger");
    let said = json!({"scopes": [{"expensive": false, "name": "Locals", "namedVariables": 5, "variablesReference": 1}]});
    let answered = played.answer(sequence, &request, &said);

    // Assert
    assert_eq!((asked, answered), (Ok(()), Some(())));
    assert_eq!(request, AdapterRequest::Scopes { frame_id });
    let locals = VariableScope { name: "Locals".to_owned(), variables: Some(variable_set(1)), named_count: Some(5) };
    assert_eq!(played.events.last(), Some(&DebugSessionEvent::ScopesListed { frame_id, scopes: Ok(vec![locals]) }));
}

/// Covers VARIABLES-004 and VARIABLES-051: the variables of a set are asked for in the part that is wanted, and handed on as the debugger gives them.
#[test]
fn list_variables_when_the_program_is_paused_should_ask_for_the_part_and_hand_on_its_variables() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    let set = variable_set(7);

    // Act
    let asked = played.run(|session| session.list_variables(set, 100, 50));
    let (sequence, request) = played.receive().expect("the session asks the debugger");
    let said = json!({"variables": [{"evaluateName": "cart.Owner", "name": "Owner", "type": "string", "value": "\"Ada\"", "variablesReference": 0}]});
    let answered = played.answer(sequence, &request, &said);

    // Assert
    assert_eq!((asked, answered), (Ok(()), Some(())));
    assert_eq!(request, AdapterRequest::Variables { set, first: 100, count: 50 });
    let owner = DebuggedVariable {
        name: "Owner".to_owned(),
        value: "\"Ada\"".to_owned(),
        type_name: "string".to_owned(),
        evaluate_name: "cart.Owner".to_owned(),
        members: None,
        named_count: None,
    };
    assert_eq!(played.events.last(), Some(&DebugSessionEvent::VariablesListed { set, first: 100, variables: Ok(vec![owner]) }));
}

/// Covers VARIABLES-007: the debugger's names for frames and sets of variables hold only while the program is paused, so nothing is asked otherwise.
#[test]
fn list_scopes_and_list_variables_when_the_program_is_not_paused_should_return_not_paused() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    let waiting_before = played.pending.len();

    // Act
    let scopes = played.run(|session| session.list_scopes(CallFrameId::new(10)));
    let variables = played.run(|session| session.list_variables(variable_set(7), 0, 0));

    // Assert
    let expected = Err(DebugSessionError::NotPaused { state: DebugSessionState::Running });
    assert_eq!((scopes, variables), (expected.clone(), expected));
    assert_eq!(played.pending.len(), waiting_before);
}

/// Covers AGENTS.md rule 30: when the debugger refuses to list scopes or variables, the reason is handed on in their place, and the session goes on.
#[test]
fn handle_answer_when_the_debugger_refuses_scopes_or_variables_should_hand_on_the_reason() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    let frame_id = CallFrameId::new(10);
    let set = variable_set(7);

    // Act
    let asked_scopes = played.run(|session| session.list_scopes(frame_id));
    let refused_scopes = played.refuse_next("the frame is gone");
    let scopes_event = played.events.last().cloned();
    let asked_variables = played.run(|session| session.list_variables(set, 0, 0));
    let refused_variables = played.refuse_next("the value is gone");
    let variables_event = played.events.last().cloned();

    // Assert
    assert_eq!((asked_scopes, asked_variables), (Ok(()), Ok(())));
    assert_eq!((refused_scopes, refused_variables), (Some(AdapterRequest::Scopes { frame_id }), Some(AdapterRequest::Variables { set, first: 0, count: 0 })));
    let has_scopes_reason = matches!(&scopes_event, Some(DebugSessionEvent::ScopesListed { frame_id: of, scopes: Err(reason) }) if *of == frame_id && reason.contains("the frame is gone"));
    let has_variables_reason = matches!(
        &variables_event,
        Some(DebugSessionEvent::VariablesListed { set: of, first: 0, variables: Err(reason) }) if *of == set && reason.contains("the value is gone")
    );
    assert!(has_scopes_reason && has_variables_reason, "events: {scopes_event:?}, {variables_event:?}");
    assert!(matches!(played.session.state(), DebugSessionState::Paused { .. }), "state: {:?}", played.session.state());
}

/// Covers VARIABLES-007: an answer that was asked for in an earlier pause says nothing about the program as it stands now, and is dropped.
#[test]
fn handle_answer_when_the_program_ran_on_since_should_drop_the_scopes_and_variables() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    played.run(|session| session.list_scopes(CallFrameId::new(10))).expect("the program is paused");
    played.run(|session| session.list_variables(variable_set(7), 0, 0)).expect("the program is paused");
    let (scopes_sequence, scopes_request) = played.receive().expect("the session asks for the scopes");
    let (variables_sequence, variables_request) = played.receive().expect("the session asks for the variables");
    played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });
    played.report(paused(PauseReason::Step, Some(MAIN_THREAD)));

    // Act
    let scopes = played.answer(scopes_sequence, &scopes_request, &json!({"scopes": []}));
    let variables = played.answer(variables_sequence, &variables_request, &json!({"variables": []}));

    // Assert
    assert_eq!((scopes, variables), (Some(()), Some(())));
    let is_listing = |event: &DebugSessionEvent| matches!(event, DebugSessionEvent::ScopesListed { .. } | DebugSessionEvent::VariablesListed { .. });
    assert!(!played.events.iter().any(is_listing), "events: {:?}", played.events);
}

/// Returns the answer about an exception of the type `System.InvalidOperationException` with `message`, as the protocol writes it.
fn thrown(message: &str) -> Value {
    json!({
        "breakMode": "unhandled",
        "description": "An unhandled exception",
        "details": {
            "evaluateName": "$exception", "formattedDescription": "**System.InvalidOperationException**", "fullTypeName": "System.InvalidOperationException",
            "message": message, "source": "Shop.App", "stackTrace": "   at Shop.App.Program.Main()", "typeName": "InvalidOperationException"
        },
        "exceptionId": "CLR/System.InvalidOperationException"
    })
}

/// Returns the type and the message of the exception that the session of `played` knows.
fn known_exception(played: &PlayedSession) -> Option<(String, Option<String>)> {
    played.session.exception().map(|exception| (exception.details.full_type_name.clone(), exception.details.message.clone()))
}

/// Covers DEBUGRUN-060 and DEBUGRUN-072: when the program pauses at an exception, the session asks the debugger for it, in the thread that paused, and
/// keeps what the debugger tells until the program runs on.
#[test]
fn handle_event_when_the_program_pauses_at_an_exception_should_ask_for_it_and_keep_it_until_the_program_runs_on() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");

    // Act
    played.report(paused(PauseReason::Exception, Some(MAIN_THREAD)));
    let before_the_answers = known_exception(&played);
    let frames_request = played.list_frames(&json!([]));
    let (sequence, request) = played.receive().expect("the session asks for the exception");
    let answered = played.answer(sequence, &request, &thrown("the cart is empty"));
    let while_paused = known_exception(&played);
    let events_while_paused = played.events.clone();
    played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });

    // Assert
    assert!(matches!(frames_request, Some(AdapterRequest::StackTrace { .. })), "unexpected request: {frames_request:?}");
    assert_eq!((request, answered), (AdapterRequest::ExceptionInfo { thread_id: MAIN_THREAD }, Some(())));
    assert_eq!(before_the_answers, None);
    assert_eq!(while_paused, Some(("System.InvalidOperationException".to_owned(), Some("the cart is empty".to_owned()))));
    assert_eq!(events_while_paused.last(), Some(&DebugSessionEvent::ExceptionChanged));
    assert_eq!(known_exception(&played), None);
    assert_eq!(played.events.iter().filter(|event| **event == DebugSessionEvent::ExceptionChanged).count(), 2);
}

/// Covers DEBUGRUN-060: a pause for another reason, or one that names no thread, asks for no exception. Every request of a session leaves an answer to
/// wait for, so none is waited for when nothing was asked.
#[test]
fn handle_event_when_the_pause_is_no_exception_of_a_thread_should_ask_for_no_exception() {
    // Arrange
    let at_a_breakpoint = PlayedSession::start_paused().expect("the program is paused");
    let mut without_a_thread = PlayedSession::start().expect("the session starts its debugger");
    let waiting_before = without_a_thread.pending.len();

    // Act
    without_a_thread.report(paused(PauseReason::Exception, None));

    // Assert
    assert_eq!((at_a_breakpoint.pending.len(), known_exception(&at_a_breakpoint)), (0, None));
    assert_eq!((without_a_thread.pending.len(), known_exception(&without_a_thread)), (waiting_before, None));
}

/// Covers DEBUGRUN-060 and AGENTS.md rule 30: when the debugger refuses to tell of the exception, or tells of it after the program has run on, the session
/// knows none, and stays as it is.
#[test]
fn handle_answer_when_the_exception_is_refused_or_of_an_earlier_pause_should_know_none() {
    // Arrange
    let mut refused = PlayedSession::start_running().expect("the program runs");
    let mut late = PlayedSession::start_running().expect("the program runs");
    for played in [&mut refused, &mut late] {
        played.report(paused(PauseReason::Exception, Some(MAIN_THREAD)));
        played.list_frames(&json!([])).expect("the session asks for the frames");
    }

    // Act
    let refusal = refused.refuse_next("the thread is not paused at an exception");
    let (sequence, request) = late.receive().expect("the session asks for the exception");
    late.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });
    late.report(paused(PauseReason::Step, Some(MAIN_THREAD)));
    let answered = late.answer(sequence, &request, &thrown("the cart is empty"));

    // Assert
    assert_eq!((refusal, answered), (Some(AdapterRequest::ExceptionInfo { thread_id: MAIN_THREAD }), Some(())));
    assert_eq!((known_exception(&refused), known_exception(&late)), (None, None));
    assert_eq!(refused.session.state(), &paused_state(PauseReason::Exception, Some(MAIN_THREAD)));
    assert!(!late.events.contains(&DebugSessionEvent::ExceptionChanged), "events: {:?}", late.events);
}

/// Covers DEBUGRUN-125 with AGENTS.md rule 30: when the debugger does not tell the exception that the program is paused at, the session says why until the
/// program runs on: the answer was too long, the debugger refused, or it did not say which thread paused.
#[test]
fn untold_exception_when_the_debugger_does_not_tell_it_should_say_why_until_the_program_runs_on() {
    // Arrange
    let too_long = "a".repeat(usize::try_from(MAXIMUM_MESSAGE_LENGTH).unwrap_or(usize::MAX));
    let cases = [
        (Some(MAIN_THREAD), Some(too_long.as_str()), "The text of the exception is too long to show."),
        (Some(MAIN_THREAD), Some("no such\r\nthread"), "The debugger did not tell the exception: no such thread"),
        (None, None, "The debugger did not say which thread paused, so the exception is not known."),
    ];

    for (thread_id, refusal, expected) in cases {
        let mut played = PlayedSession::start_running().expect("the program runs");
        let before = played.session.untold_exception().map(ToOwned::to_owned);
        played.report(paused(PauseReason::Exception, thread_id));
        played.list_frames(&json!([])).expect("the session asks for the frames of the thread that it knows");

        // Act
        let refused = refusal.map(|words| played.refuse_next(words));
        let while_paused = played.session.untold_exception().map(ToOwned::to_owned);
        let events_while_paused = played.events.clone();
        played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });

        // Assert
        assert_eq!((before, refused.is_some_and(|request| request.is_none())), (None, false), "{expected}");
        assert_eq!((while_paused.as_deref(), known_exception(&played)), (Some(expected), None));
        assert!(events_while_paused.contains(&DebugSessionEvent::ExceptionChanged), "{expected}: {events_while_paused:?}");
        assert_eq!((played.session.untold_exception(), played.events.last()), (None, Some(&DebugSessionEvent::ExceptionChanged)), "{expected}");
    }
}

/// Covers DEBUGRUN-027: what was asked about a pause is no longer wanted once the pause is over, whether the program runs on or has paused anew. Each
/// request about it that still waits is cancelled at the debugger, by its number, and nothing follows from it in the session.
#[test]
fn handle_event_when_the_pause_is_over_should_cancel_what_was_asked_about_it() {
    // Arrange
    let cases = [
        ("the program runs on", DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) }, 0),
        ("the program has paused anew", paused(PauseReason::Step, Some(MAIN_THREAD)), 1),
    ];

    for (case, over, asked_anew) in cases {
        let mut played = PlayedSession::start_running().expect("the program runs");
        played.report(paused(PauseReason::Exception, Some(MAIN_THREAD)));
        played.run(|session| session.list_scopes(CallFrameId::new(10))).expect("the program is paused");
        played.run(|session| session.list_variables(variable_set(7), 0, 0)).expect("the program is paused");
        let asked: Vec<(u64, AdapterRequest)> = (0..4).filter_map(|_| played.receive()).collect();
        let events_before = played.events.len();

        // Act
        played.report(over);

        // Assert
        let are_all_answered = asked.iter().all(|_| played.deliver().is_some());
        assert!(are_all_answered, "{case}: an answer that is no longer wanted is still waited for");
        let written: Vec<AdapterRequest> = (0..asked.len().saturating_add(asked_anew)).filter_map(|_| played.receive()).map(|(_, request)| request).collect();
        let cancelled: Vec<u64> =
            written.iter().filter_map(|request| if let AdapterRequest::Cancel { request_id } = request { Some(*request_id) } else { None }).collect();
        let asked_numbers: Vec<u64> = asked.iter().map(|(sequence, _)| *sequence).collect();
        assert_eq!(asked.len(), 4, "{case}: the frames, the exception, the scopes and the variables are asked for: {asked:?}");
        assert_eq!(cancelled, asked_numbers, "{case}: written: {written:?}");
        let has_only_changed_state =
            played.events.get(events_before..).is_some_and(|events| events.iter().all(|event| *event == DebugSessionEvent::StateChanged));
        assert!(has_only_changed_state, "{case}: events: {:?}", played.events);
        assert_eq!((played.session.frames(), known_exception(&played)), (&PausedFrames::Unknown, None), "{case}");
    }
}

/// Covers DEBUGRUN-027: what a command asked for and the breakpoints that the debugger was told stay wanted when a pause is over. Nothing of them is
/// cancelled, and their answers are taken when they come.
#[test]
fn handle_event_when_the_pause_is_over_should_keep_waiting_for_a_command_and_for_breakpoints() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    let step = played.session.set_breakpoints(cart(), plain_breakpoints([22]));
    played.take(step);
    played.run(DebugSession::resume).expect("a paused program can run on");
    let (breakpoints_sequence, breakpoints_request) = played.receive().expect("the session tells the debugger the breakpoints");
    let (resume_sequence, resume_request) = played.receive().expect("the session asks the debugger to let the program run on");

    // Act
    played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });

    // Assert
    let source = json!({"name": "Cart.cs", "path": "shop/Cart.cs"});
    let said = json!({"breakpoints": [{"id": 1, "line": 22, "endLine": 22, "verified": true, "source": source}]});
    let answered = [played.answer(breakpoints_sequence, &breakpoints_request, &said), played.answer(resume_sequence, &resume_request, &json!({}))];
    assert_eq!(answered, [Some(()), Some(())]);
    assert_eq!(cart_breakpoints(&played), [SessionBreakpoint { line: 22, binding: BreakpointBinding::Bound { line: 22 } }]);
    let paused_again = played.run(DebugSession::pause);
    let written_next = played.receive().map(|(_, request)| request);
    assert_eq!((paused_again, written_next), (Ok(()), Some(AdapterRequest::Pause { thread_id: MAIN_THREAD })), "nothing was cancelled");
}

/// Covers DEBUGRUN-027: before the program is let run, what was asked about variables is cancelled at the debugger, so that Continue or a step does not wait
/// behind it. When the debugger refuses the command, the program is still paused, and the session says that what was cancelled does not come any more.
#[test]
fn resume_and_step_when_variables_are_asked_for_should_cancel_them_first() {
    let commands: [(&str, SessionCommand); 2] = [("continue", DebugSession::resume), ("next", |session| session.step(DebugStepKind::Over))];
    for (command, let_run) in commands {
        // Arrange
        let mut played = PlayedSession::start_paused().expect("the program is paused");
        played.run(|session| session.list_scopes(CallFrameId::new(10))).expect("the program is paused");
        played.run(|session| session.list_variables(variable_set(7), 0, 0)).expect("the program is paused");
        let asked: Vec<u64> = (0..2).filter_map(|_| played.receive()).map(|(sequence, _)| sequence).collect();
        let events_before = played.events.len();

        // Act
        let outcome = played.run(let_run);

        // Assert
        let written: Vec<(u64, AdapterRequest)> = (0..3).filter_map(|_| played.receive()).collect();
        let [(_, first), (_, second), (sequence, last)] = written.as_slice() else { panic!("{command}: {written:?}") };
        let cancelled = [first, second].map(|request| if let AdapterRequest::Cancel { request_id } = request { Some(*request_id) } else { None });
        assert_eq!((outcome, asked.len(), last.command()), (Ok(()), 2, command));
        assert_eq!(cancelled.into_iter().flatten().collect::<Vec<u64>>(), asked, "{command}: {written:?}");
        played.process.refuse(*sequence, command, "no pears").expect("the client reads");
        let are_delivered = (0..3).all(|_| played.deliver().is_some());
        assert!(are_delivered, "{command}: what was cancelled is still waited for");
        let told = played.events.get(events_before..).unwrap_or_default();
        assert!(matches!(told, [DebugSessionEvent::VariablesCancelled, DebugSessionEvent::CommandRefused { .. }]), "{command}: {told:?}");
    }
}

/// Covers DEBUGRUN-027: what was asked about variables is cancelled when it is not wanted any more, for example because another frame was chosen. Nothing
/// follows from it, and what is asked afterwards is answered.
#[test]
fn cancel_variables_when_variables_are_asked_for_should_cancel_only_what_was_asked_so_far() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    played.run(|session| session.list_variables(variable_set(7), 0, 0)).expect("the program is paused");
    let (cancelled_sequence, _) = played.receive().expect("the session asks for the variables");
    let events_before = played.events.len();

    // Act
    played.session.cancel_variables();

    // Assert
    assert_eq!(played.receive().map(|(_, request)| request), Some(AdapterRequest::Cancel { request_id: cancelled_sequence }));
    assert_eq!((played.deliver(), played.events.len()), (Some(()), events_before));
    played.run(|session| session.list_variables(variable_set(8), 0, 0)).expect("the program is paused");
    let (sequence, request) = played.receive().expect("the session asks for the variables");
    played.answer(sequence, &request, &json!({"variables": []})).expect("the answer comes");
    assert_eq!(played.events.last(), Some(&DebugSessionEvent::VariablesListed { set: variable_set(8), first: 0, variables: Ok(Vec::new()) }));
}

/// Returns the answers of the evaluations that ended so far, each with its number.
fn evaluated(played: &PlayedSession) -> Vec<(u64, ExpressionAnswer)> {
    let ended = |event: &DebugSessionEvent| {
        if let DebugSessionEvent::ExpressionEvaluated { number, answer } = event { Some((*number, answer.clone())) } else { None }
    };
    played.events.iter().filter_map(ended).collect()
}

/// Covers IMMEDIATE-003 and IMMEDIATE-005: an expression is evaluated in the frame that was asked for, then the first hundred members of its value are listed,
/// and the answer has both. While that goes on no second one begins, and the cancelling of what the variables windows asked for leaves it alone.
#[test]
fn evaluate_when_the_value_has_members_should_tell_it_with_them() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    let frame_id = CallFrameId::new(10);

    // Act
    let begun = played.run(|session| session.evaluate(4, "gates".to_owned(), frame_id));
    let second = played.run(|session| session.evaluate(5, "depth".to_owned(), frame_id));
    let has_cancelled_variables = played.session.cancel_variables();
    let (sequence, request) = played.receive().expect("the debugger is asked for the value");
    played.answer(sequence, &request, &json!({"result": "Count = 120", "type": "List", "variablesReference": 7, "namedVariables": 120}));
    let before_the_members = evaluated(&played);
    let (members_sequence, members_request) = played.receive().expect("the debugger is asked for the members");
    let member = json!({"evaluateName": "gates[0]", "name": "[0]", "type": "int", "value": "3", "variablesReference": 0});
    played.answer(members_sequence, &members_request, &json!({"variables": [member]}));

    // Assert
    assert_eq!((begun, second, has_cancelled_variables), (Ok(()), Err(DebugSessionError::AlreadyEvaluating), false));
    assert_eq!(request, AdapterRequest::evaluate("gates".to_owned(), frame_id));
    assert_eq!(members_request, AdapterRequest::Variables { set: variable_set(7), first: 0, count: EVALUATED_MEMBER_LIMIT });
    let all = evaluated(&played);
    let [(4, ExpressionAnswer::Value { text, members: Ok(members), other_count: 119 })] = all.as_slice() else { panic!("{all:?}") };
    assert_eq!((before_the_members.len(), text.as_str(), members.len()), (0, "Count = 120", 1));
}

/// Covers IMMEDIATE-005 and IMMEDIATE-012: the debugger's refusal is told in its own words, line breaks and all, and the next expression can be evaluated.
#[test]
fn evaluate_when_the_debugger_refuses_should_tell_its_words_unchanged() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    let words = "error CS0103:\n  The name 'nothing' does not exist";

    // Act
    played.run(|session| session.evaluate(1, "nothing".to_owned(), CallFrameId::new(10))).expect("the program is paused");
    played.refuse_next(words);
    let next = played.run(|session| session.evaluate(2, "depth".to_owned(), CallFrameId::new(10)));

    // Assert
    assert_eq!((evaluated(&played), next), (vec![(1, ExpressionAnswer::Refused { words: words.to_owned() })], Ok(())));
}

/// Covers IMMEDIATE-010 and IMMEDIATE-011: a program that is not paused, or that was let run already, is asked for no value.
#[test]
fn evaluate_when_the_program_is_not_paused_should_return_why() {
    // Arrange
    let mut running = PlayedSession::start_running().expect("the program runs");
    let mut resuming = PlayedSession::start_paused().expect("the program is paused");
    resuming.run(DebugSession::resume).expect("a paused program can run on");

    // Act
    let outcomes = [&mut running, &mut resuming].map(|played| played.run(|session| session.evaluate(1, "depth".to_owned(), CallFrameId::new(10))));

    // Assert
    assert_eq!(outcomes, [Err(DebugSessionError::NotPaused { state: DebugSessionState::Running }), Err(DebugSessionError::AlreadyResuming)]);
}

/// Covers IMMEDIATE-012 with DEBUGRUN-027: giving an evaluation up cancels it at the debugger, tells nothing, and drops the answer that comes all the same.
/// Another one can begin at once.
#[test]
fn cancel_expression_when_one_is_evaluated_should_drop_its_answer() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    let without_one = played.session.cancel_expression();
    played.run(|session| session.evaluate(1, "Slow()".to_owned(), CallFrameId::new(10))).expect("the program is paused");
    let (sequence, request) = played.receive().expect("the debugger is asked for the value");

    // Act
    let has_given_up = played.session.cancel_expression();
    let next = played.run(|session| session.evaluate(2, "depth".to_owned(), CallFrameId::new(10)));
    let cancelled = played.receive().map(|(_, asked)| asked);
    played.answer(sequence, &request, &json!({"result": "1", "type": "int", "variablesReference": 0}));

    // Assert
    assert_eq!((without_one, has_given_up, next), (false, true, Ok(())));
    assert_eq!((cancelled, evaluated(&played)), (Some(AdapterRequest::Cancel { request_id: sequence }), Vec::new()));
}

/// What makes a paused program go on.
type WayOn = fn(&mut PlayedSession);

/// Covers IMMEDIATE-012 with DEBUGRUN-027: Continue does not wait behind an evaluation. It is given up before, and told as over once, and so it is when the
/// debugger says that the program runs or has paused anew.
#[test]
fn evaluate_when_the_program_goes_on_should_tell_that_there_is_no_answer() {
    // Arrange
    let ways: [(&str, WayOn); 3] = [
        ("Continue", |played| played.run(DebugSession::resume).expect("a paused program can run on")),
        ("it runs", |played| played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) })),
        ("it pauses anew", |played| played.report(paused(PauseReason::Step, Some(MAIN_THREAD)))),
    ];

    for (case, go_on) in ways {
        let mut played = PlayedSession::start_paused().expect("the program is paused");
        played.run(|session| session.evaluate(1, "Slow()".to_owned(), CallFrameId::new(10))).expect("the program is paused");
        let (sequence, _) = played.receive().expect("the debugger is asked for the value");

        // Act
        go_on(&mut played);

        // Assert
        assert_eq!(played.receive().map(|(_, request)| request), Some(AdapterRequest::Cancel { request_id: sequence }), "{case}");
        assert_eq!(evaluated(&played), [(1, ExpressionAnswer::RanOn)], "{case}");
    }
}

/// Covers IMMEDIATE-012 (edge case: the program ends through the input): the end of the session ends the evaluation, whichever way it ends.
#[test]
fn evaluate_when_the_session_ends_should_tell_that_there_is_no_answer() {
    // Arrange
    let ends =
        [("the program ends", DebugAdapterEvent::Terminated), ("the debugger breaks down", DebugAdapterEvent::AdapterStopped { reason: "gone".to_owned() })];

    for (case, end) in ends {
        let mut played = PlayedSession::start_paused().expect("the program is paused");
        played.run(|session| session.evaluate(1, "Leave()".to_owned(), CallFrameId::new(10))).expect("the program is paused");

        // Act
        played.report(end);

        // Assert
        assert_eq!(evaluated(&played), [(1, ExpressionAnswer::SessionEnded)], "{case}");
        assert!(matches!(played.session.state(), DebugSessionState::Ended(_)), "{case}");
    }
}

/// Returns the plan that asks for `text`.
fn plan_of(text: &str) -> EvaluationStep {
    EvaluationStep::Ask { parts: vec![EvaluationPart::Text(text.to_owned())], may_be_exception: false }
}

/// Has the session of `played` carry out the plan that asks for `text`, with the number `number`.
fn ask_plan(played: &mut PlayedSession, number: u64, text: &str) -> Result<(), DebugSessionError> {
    played.run(|session| session.evaluate_plan(number, plan_of(text), CallFrameId::new(10)))
}

/// Returns the text of the next request, which asks for a value or sets one, and answers it with the number `result`.
fn answer_value(played: &mut PlayedSession, result: &str) -> Option<String> {
    let (sequence, request) = played.receive()?;
    played.answer(sequence, &request, &json!({"result": result, "type": "int", "variablesReference": 0}))?;
    if let AdapterRequest::Evaluate { expression, .. } = request { Some(expression) } else { None }
}

/// Returns the end of the plan `number` with the number `text` as its value.
fn finished(number: u64, text: &str) -> FinishedPlan {
    let value = EvaluatedValue { text: text.to_owned(), type_name: Some("int".to_owned()), members: None, named_count: None };
    FinishedPlan { number, answer: PlanAnswer::Value(value) }
}

/// Covers EXPREAD-013 with VARIABLES-093: plans run one after the other in the order in which they came, and the user's expression takes its turn between them.
#[test]
fn evaluate_plan_when_others_wait_should_ask_for_one_after_the_other() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");

    // Act
    ask_plan(&mut played, 1, "first").expect("the program is paused");
    ask_plan(&mut played, 2, "second").expect("the program is paused");
    played.run(|session| session.evaluate(7, "typed".to_owned(), CallFrameId::new(10))).expect("no other expression of the user is evaluated");
    ask_plan(&mut played, 3, "third").expect("the program is paused");
    let another = played.run(|session| session.evaluate(8, "typed".to_owned(), CallFrameId::new(10)));
    let mut waiting_answers = Vec::new();
    let mut asked = Vec::new();
    for result in ["1", "2", "3", "4"] {
        waiting_answers.push(played.pending.len());
        asked.push(answer_value(&mut played, result));
    }

    // Assert
    assert_eq!(another, Err(DebugSessionError::AlreadyEvaluating));
    assert_eq!(asked, ["first", "second", "typed", "third"].map(|text| Some(text.to_owned())));
    assert_eq!(waiting_answers, [1; 4]);
    assert_eq!(played.finished_plans, [finished(1, "1"), finished(2, "2"), finished(3, "4")]);
    assert_eq!(evaluated(&played), [(7, ExpressionAnswer::Value { text: "3".to_owned(), members: Ok(Vec::new()), other_count: 0 })]);
}

/// Covers EXPREAD-013: a plan with several steps keeps its turn until its end, and one that asks nothing ends in its turn.
#[test]
fn evaluate_plan_when_it_has_several_steps_should_end_before_the_next_one_begins() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    let inner = EvaluationPart::Step(plan_of("inner"));
    let nested =
        EvaluationStep::Ask { parts: vec![EvaluationPart::Text("Twice(".to_owned()), inner, EvaluationPart::Text(")".to_owned())], may_be_exception: false };
    let constant = EvaluationStep::Constant { value: "5".to_owned(), type_name: Some("int".to_owned()) };

    // Act
    played.run(|session| session.evaluate_plan(1, nested, CallFrameId::new(10))).expect("the program is paused");
    played.run(|session| session.evaluate_plan(2, constant.clone(), CallFrameId::new(10))).expect("the program is paused");
    ask_plan(&mut played, 3, "last").expect("the program is paused");
    let asked = ["4", "8", "9"].map(|result| answer_value(&mut played, result));
    played.run(|session| session.evaluate_plan(4, constant, CallFrameId::new(10))).expect("the program is paused");

    // Assert
    assert_eq!(asked, ["inner", "Twice(4)", "last"].map(|text| Some(text.to_owned())));
    assert_eq!(played.finished_plans, [finished(1, "8"), finished(2, "5"), finished(3, "9"), finished(4, "5")]);
}

/// Covers EXPREAD-013: the debugger's refusal ends one plan, in our own words, and the next one goes on.
#[test]
fn evaluate_plan_when_the_debugger_refuses_should_end_that_plan_alone() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    ask_plan(&mut played, 1, "broken").expect("the program is paused");
    ask_plan(&mut played, 2, "whole").expect("the program is paused");

    // Act
    played.refuse_next("error: 0x80070057");
    let next = answer_value(&mut played, "2");

    // Assert
    let failed = FinishedPlan { number: 1, answer: PlanAnswer::Failed(ExpressionFailure::NotEvaluable) };
    assert_eq!((next, played.finished_plans), (Some("whole".to_owned()), vec![failed, finished(2, "2")]));
}

/// Covers EXPREAD-013: a program that is not paused, or that was let run already, is asked for nothing, and no end of the plan is told.
#[test]
fn evaluate_plan_when_the_program_is_not_paused_should_return_why() {
    // Arrange
    let mut running = PlayedSession::start_running().expect("the program runs");
    let mut resuming = PlayedSession::start_paused().expect("the program is paused");
    resuming.run(DebugSession::resume).expect("a paused program can run on");

    // Act
    let outcomes = [&mut running, &mut resuming].map(|played| ask_plan(played, 1, "depth"));

    // Assert
    assert_eq!(outcomes, [Err(DebugSessionError::NotPaused { state: DebugSessionState::Running }), Err(DebugSessionError::AlreadyResuming)]);
    assert_eq!((running.finished_plans.len(), resuming.finished_plans.len()), (0, 0));
}

/// Covers EXPREAD-013: a plan that waits can be withdrawn and is never asked for; the one that runs cannot, and ends with its answer.
#[test]
fn withdraw_plan_when_it_waits_should_end_it_and_leave_the_one_that_runs() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    for (number, text) in [(1, "first"), (2, "second"), (3, "third")] {
        ask_plan(&mut played, number, text).expect("the program is paused");
    }

    // Act
    for number in [1, 2, 2, 9] {
        played.run(|session| Ok(session.withdraw_plan(number))).expect("withdrawing does not fail");
    }
    let withdrawn = played.finished_plans.clone();
    let asked = ["1", "3"].map(|result| answer_value(&mut played, result));

    // Assert
    assert_eq!(withdrawn, [FinishedPlan { number: 2, answer: PlanAnswer::Withdrawn }]);
    assert_eq!(asked, ["first", "third"].map(|text| Some(text.to_owned())));
    assert_eq!(played.finished_plans.get(1..), Some([finished(1, "1"), finished(3, "3")].as_slice()));
}

/// Covers EXPREAD-013 with DEBUGRUN-027: when the program goes on, the plan that runs and those that wait end once each, and the late answer is dropped.
#[test]
fn evaluate_plan_when_the_program_goes_on_should_end_every_plan_once() {
    // Arrange
    let ways: [(&str, WayOn); 4] = [
        ("Continue", |played| played.run(DebugSession::resume).expect("a paused program can run on")),
        ("a step", |played| played.run(|session| session.step(DebugStepKind::Over)).expect("a paused program can take a step")),
        ("it runs", |played| played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) })),
        ("it pauses anew", |played| played.report(paused(PauseReason::Step, Some(MAIN_THREAD)))),
    ];

    for (case, go_on) in ways {
        let mut played = PlayedSession::start_paused().expect("the program is paused");
        ask_plan(&mut played, 1, "Slow()").expect("the program is paused");
        ask_plan(&mut played, 2, "depth").expect("the program is paused");
        let (sequence, request) = played.receive().expect("the debugger is asked for the value");

        // Act
        go_on(&mut played);
        let cancelled = played.receive().map(|(_, asked)| asked);
        played.answer(sequence, &request, &json!({"result": "1", "type": "int", "variablesReference": 0}));

        // Assert
        assert_eq!(cancelled, Some(AdapterRequest::Cancel { request_id: sequence }), "{case}");
        assert_eq!(played.finished_plans, [1, 2].map(|number| FinishedPlan { number, answer: PlanAnswer::RanOn }), "{case}");
    }
}

/// Covers EXPREAD-013: the end of the session ends every plan once, and the user's expression that waited too.
#[test]
fn evaluate_plan_when_the_session_ends_should_end_every_plan_once() {
    // Arrange
    let ends =
        [("the program ends", DebugAdapterEvent::Terminated), ("the debugger breaks down", DebugAdapterEvent::AdapterStopped { reason: "gone".to_owned() })];

    for (case, end) in ends {
        let mut played = PlayedSession::start_paused().expect("the program is paused");
        ask_plan(&mut played, 1, "Leave()").expect("the program is paused");
        ask_plan(&mut played, 2, "depth").expect("the program is paused");
        played.run(|session| session.evaluate(7, "typed".to_owned(), CallFrameId::new(10))).expect("no other expression of the user is evaluated");

        // Act
        played.report(end);

        // Assert
        assert_eq!(played.finished_plans, [1, 2].map(|number| FinishedPlan { number, answer: PlanAnswer::SessionEnded }), "{case}");
        assert_eq!(evaluated(&played), [(7, ExpressionAnswer::SessionEnded)], "{case}");
    }
}

/// Covers IMMEDIATE-012 with EXPREAD-013: giving up the user's expression lets the plans behind it go on, and one that only waits is given up without a word to
/// the debugger.
#[test]
fn cancel_expression_when_plans_wait_should_let_them_go_on() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    played.run(|session| session.evaluate(7, "Slow()".to_owned(), CallFrameId::new(10))).expect("the program is paused");
    ask_plan(&mut played, 1, "depth").expect("the program is paused");
    let (sequence, _) = played.receive().expect("the debugger is asked for the value");

    // Act
    let has_given_up = played.session.cancel_expression();
    let cancelled = played.receive().map(|(_, request)| request);
    played.deliver().expect("the request that was given up ends");
    played.run(|session| session.evaluate(8, "typed".to_owned(), CallFrameId::new(10))).expect("the other expression was given up");
    let has_given_up_waiting = played.session.cancel_expression();
    let asked = answer_value(&mut played, "3");

    // Assert
    assert_eq!((has_given_up, has_given_up_waiting), (true, true));
    assert_eq!((cancelled, asked), (Some(AdapterRequest::Cancel { request_id: sequence }), Some("depth".to_owned())));
    assert_eq!((played.finished_plans.as_slice(), evaluated(&played), played.pending.len()), ([finished(1, "3")].as_slice(), Vec::new(), 0));
}

/// Covers DEBUGRUN-056 and AGENTS.md rule 30: a debugger that lists no call at all has told as little as one that refuses, so the session keeps why there are
/// none in place of the frames, and stays paused.
#[test]
fn handle_answer_when_the_debugger_lists_no_frame_at_all_should_keep_why_there_are_none() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    played.report(paused(PauseReason::Requested, Some(MAIN_THREAD)));

    // Act
    let listed = played.list_frames(&json!([]));

    // Assert
    assert!(matches!(listed, Some(AdapterRequest::StackTrace { .. })), "{listed:?}");
    let is_told = matches!(played.session.frames(), PausedFrames::Refused { reason } if reason.contains("no calls"));
    assert!(is_told, "frames: {:?}", played.session.frames());
    assert_eq!(played.session.state(), &paused_state(PauseReason::Requested, Some(MAIN_THREAD)));
    assert_eq!(played.events.last(), Some(&DebugSessionEvent::FramesChanged));
}

/// Covers DEBUGRUN-027 and DEBUGRUN-029: when a session ends, nothing is cancelled, because its debugger is ended with it.
#[test]
fn stop_when_the_frames_of_the_pause_are_still_asked_for_should_cancel_nothing() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    let asked = played.receive().map(|(_, request)| request);

    // Act
    let step = played.session.stop();

    // Assert
    played.take(step);
    let delivered = played.deliver();
    assert!(matches!(asked, Some(AdapterRequest::StackTrace { .. })), "asked: {asked:?}");
    assert_eq!(delivered, Some(()), "the answer that the ended debugger owes is still waited for");
    assert!(played.process.wait_until_closed(), "the debugger is ended with the session");
    let is_cancellation = |message: &ReceivedMessage| matches!(message, ReceivedMessage::Request { request: AdapterRequest::Cancel { .. }, .. });
    assert!(!played.process.received().iter().any(is_cancellation), "received: {:?}", played.process.received());
}

/// Covers DEBUGRUN-056: of a debugger that lists more frames than it was asked for, the session keeps the newest that it asked for and drops the rest,
/// and the total stays the debugger's word.
#[test]
fn handle_answer_when_the_debugger_lists_more_frames_than_it_was_asked_for_should_keep_the_newest_that_were_asked_for() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    let (sequence, request) = played.receive().expect("the session asks for the frames");
    let asked_count = i64::from(LISTED_FRAME_LIMIT);
    let listed_count = asked_count.saturating_add(2);
    let listed: Vec<Value> = (0..listed_count).map(|depth| frame_json(depth, "Shop.App.Recursion.Descend()", 7)).collect();

    // Act
    let answered = played.answer(sequence, &request, &json!({"stackFrames": listed, "totalFrames": listed_count}));

    // Assert
    assert_eq!(answered, Some(()));
    let PausedFrames::Listed { frames, total_count } = played.session.frames() else { panic!("the frames are not listed: {:?}", played.session.frames()) };
    let kept = (frames.len(), frames.first().map(|frame| frame.id), frames.last().map(|frame| frame.id));
    let newest_asked_for = (usize::try_from(asked_count).unwrap_or_default(), Some(CallFrameId::new(0)), Some(CallFrameId::new(asked_count.saturating_sub(1))));
    assert_eq!(kept, newest_asked_for);
    assert_eq!(*total_count, u64::try_from(listed_count).ok());
}

/// Covers DEBUGRUN-083 (decision, 2026-12-24): why the debugger lists no frames, scopes or variables, what it says of a breakpoint in an answer, a refusal and
/// an event, and the name of the process are each one line without control characters.
#[test]
fn debugger_words_when_they_have_line_breaks_should_be_one_line_wherever_the_session_tells_them() {
    // Arrange
    let words = "one\r\ntwo\u{1b}three";
    let expected = "one two three";
    let mut played = PlayedSession::start_running().expect("the program runs");
    let not_bound = json!([{"id": 1, "line": 22, "verified": false, "message": words}]);
    let mut told = Vec::new();

    // Act
    played.report(DebugAdapterEvent::ProcessStarted { name: words.to_owned(), process_id: Some(1) });
    told.push(("the process", format!("{:?}", played.session.process_name())));
    let set = played.session.set_breakpoints(cart(), plain_breakpoints([22]));
    played.take(set);
    played.answer_breakpoints(&not_bound).expect("the breakpoints are asked for");
    told.push(("a breakpoint", format!("{:?}", cart_breakpoints(&played))));
    let again = played.session.set_breakpoints(cart(), plain_breakpoints([23]));
    played.take(again);
    played.refuse_next(words).expect("the breakpoints are asked for");
    told.push(("a refused breakpoint", format!("{:?}", cart_breakpoints(&played))));
    played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    played.refuse_next(words).expect("the frames are asked for");
    told.push(("the frames", format!("{:?}", played.session.frames())));
    played.run(|session| session.list_scopes(CallFrameId::new(10))).expect("the program is paused");
    played.refuse_next(words).expect("the scopes are asked for");
    told.push(("the scopes", format!("{:?}", played.events.last())));
    played.run(|session| session.list_variables(variable_set(7), 0, 0)).expect("the program is paused");
    played.refuse_next(words).expect("the variables are asked for");
    told.push(("the variables", format!("{:?}", played.events.last())));

    // Assert
    let wrong: Vec<_> = told.iter().filter(|(_, text)| !text.contains(expected)).collect();
    assert!(wrong.is_empty(), "not in one line: {wrong:?}");
}

/// Pauses the running program of `played` at an exception, of which the debugger says `description`, or refuses to say anything without one, and lets the
/// program run on.
fn pass_exception(played: &mut PlayedSession, description: Option<&Value>) -> Option<()> {
    played.report(paused(PauseReason::Exception, Some(MAIN_THREAD)));
    played.list_frames(&json!([]))?;
    match description {
        Some(told) => {
            let (sequence, request) = played.receive()?;
            played.answer(sequence, &request, told)?;
        }
        None => {
            played.refuse_next("the thread is not paused at an exception")?;
        }
    }
    played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });
    Some(())
}

/// Covers DEBUGRUN-063 and AGENTS.md rule 30: after a pause at an unhandled exception the exit code 0 is that of the pinned debugger and not of the program,
/// so the session ends without one. That holds also when the debugger does not say what kind of exception it was, and when it is gone before it says that
/// debugging is over. Every other code is told, and so is a 0 after an exception that something handles.
#[test]
fn handle_event_when_the_program_ends_after_an_exception_should_not_pass_on_a_zero_unless_it_was_handled() {
    let unhandled = thrown("the cart is empty");
    let mut handled = unhandled.clone();
    handled["breakMode"] = json!("always");
    let known = Some(Some("System.InvalidOperationException"));
    let over = DebugAdapterEvent::Terminated;
    let gone = DebugAdapterEvent::AdapterStopped { reason: "the debugger exited".to_owned() };
    let cases = [
        ("an unhandled exception", Some(&unhandled), 0, &over, None, known),
        ("an unhandled exception, and the debugger goes", Some(&unhandled), 0, &gone, None, known),
        ("an exception of which the debugger tells nothing", None, 0, &over, None, Some(None)),
        ("an unhandled exception with another code", Some(&unhandled), -532_462_766, &over, Some(-532_462_766), known),
        ("an exception that something handles", Some(&handled), 0, &over, Some(0), None),
    ];

    for (case, description, told_code, last_event, expected, expected_type) in cases {
        // Arrange
        let mut played = PlayedSession::start_running().expect("the program runs");
        pass_exception(&mut played, description).expect("the session asks for the frames and the exception");

        // Act
        played.report(DebugAdapterEvent::Exited { exit_code: told_code });
        played.report(last_event.clone());

        // Assert
        assert_eq!(played.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: expected }), "case: {case}");
        let type_name = played.session.unhandled_exception().map(|exception| exception.type_name.as_deref());
        assert_eq!(type_name, expected_type, "case: {case}");
    }
}

/// Returns the choice that every exception of the type `type_name` pauses the program where it is thrown.
fn breaks_at(type_name: &str) -> ExceptionBreaks {
    ExceptionBreaks { thrown: ExceptionSelection::Only(vec![type_name.to_owned()]), unhandled_by_user: ExceptionSelection::None }
}

/// Covers DEBUGRUN-065: exceptions that are chosen before the debugger is ready are told to it before the program starts, and only the last choice.
#[test]
fn set_exception_breaks_when_the_debugger_is_not_ready_yet_should_tell_them_before_the_program_starts() {
    // Arrange
    let mut played = PlayedSession::start().expect("the session starts its debugger");

    // Act
    for type_name in ["System.Exception", "System.FormatException"] {
        let step = played.session.set_exception_breaks(breaks_at(type_name));
        assert_eq!(step.pending.len(), 0, "the debugger is told nothing yet");
    }
    let opened = played.answer_next();
    let launched = played.answer_next();
    played.report(DebugAdapterEvent::Initialized);
    let told = played.receive().map(|(_, request)| request);
    let then = played.receive().map(|(_, request)| request);

    // Assert
    assert!(matches!((opened, launched), (Some(AdapterRequest::Initialize { .. }), Some(AdapterRequest::Launch(_)))), "the program is handed over");
    let expected = AdapterRequest::set_exception_breakpoints(&breaks_at("System.FormatException"));
    assert_eq!((told, then), (Some(expected), Some(AdapterRequest::ConfigurationDone)));
}

/// Brings a session into a state.
type StartSession = fn() -> Option<PlayedSession>;

/// Covers DEBUGRUN-065: exceptions that are chosen while the program runs or is paused are told to the debugger at once, and the session stays as it is.
#[test]
fn set_exception_breaks_when_the_program_runs_or_is_paused_should_tell_them_at_once() {
    let cases: [(StartSession, &str); 2] = [(PlayedSession::start_running, "running"), (PlayedSession::start_paused, "paused")];
    for (start, state) in cases {
        // Arrange
        let mut played = start().expect("the session comes this far");
        let events_before = played.events.clone();

        // Act
        let step = played.session.set_exception_breaks(breaks_at("System.FormatException"));
        played.take(step);
        let told = played.answer_next();

        // Assert
        assert_eq!(told, Some(AdapterRequest::set_exception_breakpoints(&breaks_at("System.FormatException"))), "state: {state}");
        assert_eq!((played.session.state().name(), &played.events), (state, &events_before));
    }
}

/// Covers DEBUGRUN-065 and AGENTS.md rule 30: when the debugger does not take the chosen exceptions, the user is told, and the session goes on.
#[test]
fn set_exception_breaks_when_the_debugger_refuses_should_say_so_and_go_on() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");

    // Act
    let step = played.session.set_exception_breaks(breaks_at("System.FormatException"));
    played.take(step);
    let refused = played.refuse_next("no such\nfilter");

    // Assert
    assert!(refused.is_some(), "the debugger is told");
    let expected = DebugSessionEvent::CommandRefused { reason: "The debugger did not take the exceptions to pause at: no such filter".to_owned() };
    assert_eq!(played.events.last(), Some(&expected));
    assert_eq!(played.session.state().name(), "running");
}

/// Covers DEBUGRUN-065: nothing is told to a debugger whose session has ended.
#[test]
fn set_exception_breaks_when_the_session_has_ended_should_do_nothing() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    let stopped = played.session.stop();
    played.take(stopped);

    // Act
    let step = played.session.set_exception_breaks(breaks_at("System.FormatException"));

    // Assert
    assert_eq!((step.pending.len(), step.events.len()), (0, 0));
}

/// The other thread of the program of the tests about breakpoints that do not pause.
const OTHER_THREAD: DebuggedThreadId = DebuggedThreadId::new(77);

/// Starts a session and plays the debugger until the program is paused at its first statement with `call_count` calls on its call stack, and until line 22 of
/// [`cart`] has a breakpoint that writes "here" and lets the program go on. Without a count the debugger refuses to list the frames.
fn start_with_a_message(call_count: Option<usize>) -> Option<PlayedSession> {
    let mut played = PlayedSession::start_running()?;
    let action = BreakpointMessage::new("here".to_owned()).ok().map(|message| BreakpointAction { message, should_go_on: true });
    let settings = BreakpointSettings { action, ..BreakpointSettings::default() };
    let step = played.session.set_breakpoints(cart(), vec![LineBreakpoint { id: BreakpointId::new(1), line: 22, settings }]);
    played.take(step);
    played.answer_breakpoints(&json!([{"id": 1, "line": 22, "endLine": 22, "verified": true, "source": {"name": "Cart.cs", "path": "shop/Cart.cs"}}]))?;
    played.report(paused(PauseReason::Entry, Some(MAIN_THREAD)));
    match call_count {
        Some(count) => played.list_frames(&calls(1, count))?,
        None => played.refuse_next("busy")?,
    };
    Some(played)
}

/// Returns `count` frames of [`cart`], the newest of which is on `line`.
fn calls(line: u32, count: usize) -> Value {
    (0..count).map(|index| frame_json(i64::try_from(index).unwrap_or_default(), "Shop.Cart.Total()", if index == 0 { line } else { 100 })).collect()
}

/// Returns the messages that breakpoints have written in `played`.
fn message_count(played: &PlayedSession) -> usize {
    played.events.iter().filter(|event| matches!(event, DebugSessionEvent::BreakpointMessage { .. })).count()
}

/// Covers BREAKPOINT-082: a step over a call goes on past a breakpoint in it that does not pause: out of the call, and on to the end of the statement.
#[test]
fn step_when_a_breakpoint_in_the_call_does_not_pause_should_go_on_to_its_own_end() {
    // Arrange
    let mut played = start_with_a_message(Some(1)).expect("the program is paused");

    // Act
    let stepped = played.run(|session| session.step(DebugStepKind::Over));
    let over = played.answer_next();
    played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    let at_the_breakpoint = played.session.state().clone();
    let place = played.list_frames(&calls(22, 2));
    let out = played.answer_next();
    played.report(paused(PauseReason::Step, Some(MAIN_THREAD)));
    let way_back = played.list_frames(&calls(22, 1));
    let over_again = played.answer_next();
    let pauses_before = played.session.pause_count();
    played.report(paused(PauseReason::Step, Some(MAIN_THREAD)));

    // Assert
    let thread_id = MAIN_THREAD;
    let newest = Some(AdapterRequest::StackTrace { thread_id, first_frame: 0, frame_limit: 1 });
    assert_eq!((stepped, over, at_the_breakpoint), (Ok(()), Some(AdapterRequest::StepOver { thread_id }), DebugSessionState::Running));
    assert_eq!((place, out), (newest.clone(), Some(AdapterRequest::StepOut { thread_id })));
    assert_eq!((way_back, over_again), (newest, Some(AdapterRequest::StepOver { thread_id })));
    assert_eq!((pauses_before, played.session.pause_count()), (1, 2));
    assert_eq!(played.session.state(), &paused_state(PauseReason::Step, Some(MAIN_THREAD)));
    assert_eq!(message_count(&played), 1, "the way back leads through the middle of a statement, where no breakpoint is hit");
}

/// Covers BREAKPOINT-082: a step that has come to where it would end when a breakpoint interrupts it ends there, although the breakpoint does not pause.
#[test]
fn step_when_a_breakpoint_that_does_not_pause_is_where_it_ends_should_pause_as_a_step() {
    // Arrange
    let mut played = start_with_a_message(Some(1)).expect("the program is paused");
    played.run(|session| session.step(DebugStepKind::Over)).expect("the program is paused");
    played.answer_next();

    // Act
    played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    played.list_frames(&calls(22, 1));

    // Assert
    assert_eq!(played.session.state(), &paused_state(PauseReason::Step, Some(MAIN_THREAD)));
    assert_eq!((message_count(&played), played.session.hit_count(BreakpointId::new(1))), (1, 1));
}

/// Covers BREAKPOINT-082: when the frames are not known yet, the session asks how many calls there are before the step, and asks the thread of the step when
/// another thread has come to the breakpoint.
#[test]
fn step_when_another_thread_comes_to_the_breakpoint_should_go_on_with_the_step_of_its_own_thread() {
    // Arrange
    let mut played = start_with_a_message(None).expect("the program is paused");

    // Act
    let stepped = played.run(|session| session.step(DebugStepKind::Into));
    let counted = played.list_frames(&calls(1, 1));
    let into = played.answer_next();
    played.report(paused(PauseReason::Breakpoint, Some(OTHER_THREAD)));
    let place = played.list_frames(&calls(22, 4));
    let counted_again = played.list_frames(&calls(1, 1));
    let into_again = played.answer_next();

    // Assert
    let newest = |thread_id| Some(AdapterRequest::StackTrace { thread_id, first_frame: 0, frame_limit: 1 });
    let into_of_main = Some(AdapterRequest::StepInto { thread_id: MAIN_THREAD });
    assert_eq!((stepped, counted, into), (Ok(()), newest(MAIN_THREAD), into_of_main.clone()));
    assert_eq!((place, counted_again, into_again), (newest(OTHER_THREAD), newest(MAIN_THREAD), into_of_main));
    assert_eq!((played.session.state(), message_count(&played)), (&DebugSessionState::Running, 1));
}

/// Covers BREAKPOINT-082: when the debugger does not tell how many calls there are, the session cannot take the step to its end, so the program pauses at the
/// breakpoint.
#[test]
fn step_when_it_is_not_known_how_far_it_had_come_should_pause_at_the_breakpoint() {
    // Arrange
    let mut played = start_with_a_message(None).expect("the program is paused");
    played.run(|session| session.step(DebugStepKind::Over)).expect("the program is paused");
    played.refuse_next("busy");
    played.answer_next();

    // Act
    played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    played.list_frames(&calls(22, 2));

    // Assert
    assert_eq!(played.session.state(), &paused_state(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    assert_eq!(message_count(&played), 1);
}

/// Covers BREAKPOINT-082 and AGENTS.md rule 30: when the debugger does not say where the program stands, nobody can decide, so it is paused.
#[test]
fn handle_answer_when_the_debugger_does_not_say_where_the_program_stands_should_pause() {
    // Arrange
    let mut played = start_with_a_message(Some(1)).expect("the program is paused");
    played.run(DebugSession::resume).expect("the program is paused");
    played.answer_next();

    // Act
    played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    let while_deciding = played.session.state().clone();
    let asked = played.refuse_next("busy");

    // Assert
    assert_eq!(while_deciding, DebugSessionState::Running);
    assert!(matches!(asked, Some(AdapterRequest::StackTrace { .. })), "asked: {asked:?}");
    assert_eq!(played.session.state(), &paused_state(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    assert_eq!(message_count(&played), 0);
}

/// Covers BREAKPOINT-082: Break All that comes when the debugger was just told to let the program go on is asked of the debugger, and when the program comes to
/// a breakpoint before that, it does not go on from there.
#[test]
fn pause_when_the_program_was_just_let_go_on_should_pause_it_at_the_next_breakpoint_at_the_latest() {
    // Arrange
    let mut played = start_with_a_message(Some(1)).expect("the program is paused");
    played.run(DebugSession::resume).expect("the program is paused");
    played.answer_next();
    played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    played.list_frames(&calls(22, 1));

    // Act
    let has_paused = played.run(DebugSession::pause);
    let requests = [played.answer_next(), played.answer_next()];
    played.report(paused(PauseReason::Breakpoint, Some(MAIN_THREAD)));
    played.list_frames(&calls(22, 1));

    // Assert
    let thread_id = MAIN_THREAD;
    assert_eq!((has_paused, requests), (Ok(()), [Some(AdapterRequest::Resume { thread_id }), Some(AdapterRequest::Pause { thread_id })]));
    assert_eq!(played.session.state(), &paused_state(PauseReason::Requested, Some(MAIN_THREAD)));
    assert_eq!(message_count(&played), 2);
}

/// Starts a session and plays the debugger until the program is paused at line 22 of [`cart`], which has a breakpoint with `settings`, and the debugger was
/// asked for the frames of that pause and has not listed them.
fn start_at_breakpoint(settings: BreakpointSettings) -> Option<PlayedSession> {
    let mut played = PlayedSession::start_running()?;
    let step = played.session.set_breakpoints(cart(), vec![LineBreakpoint { id: BreakpointId::new(1), line: 22, settings }]);
    played.take(step);
    played.answer_breakpoints(&json!([{"id": 1, "line": 22, "endLine": 22, "verified": true, "source": {"name": "Cart.cs", "path": "shop/Cart.cs"}}]))?;
    // A step that ends at the breakpoint is told as a step, and the pause is told before the frames are there.
    played.report(paused(PauseReason::Step, Some(MAIN_THREAD)));
    Some(played)
}

/// Every command that lets the paused program run, with the request by which it does.
fn run_commands() -> [(&'static str, SessionCommand); 4] {
    [
        ("continue", DebugSession::resume),
        ("next", |session| session.step(DebugStepKind::Over)),
        ("stepIn", |session| session.step(DebugStepKind::Into)),
        ("continue", |session| session.run_to(RunDestination { source: cart(), line: 30, is_forced: false })),
    ]
}

/// Returns the next request of the session that is not about breakpoints, with its sequence number. The debugger takes the breakpoints before it.
fn receive_run(played: &mut PlayedSession) -> Option<(u64, AdapterRequest)> {
    loop {
        let (sequence, request) = played.receive()?;
        if !matches!(request, AdapterRequest::SetBreakpoints { .. }) {
            return Some((sequence, request));
        }
        played.answer(sequence, &request, &json!({"breakpoints": []}))?;
    }
}

/// Covers BREAKPOINT-081: the hit of a breakpoint is counted also when the program is let run before the debugger has listed the frames, whichever command does
/// that. The debugger is asked to let it run only then, and only once.
#[test]
fn resume_when_the_frames_are_not_known_yet_should_still_count_the_hit() {
    for (command, let_run) in run_commands() {
        // Arrange
        let mut played = start_at_breakpoint(BreakpointSettings::default()).expect("the program is paused");

        // Act
        let outcome = played.run(let_run);
        let again = played.run(DebugSession::resume);
        let state_before = played.session.state().clone();
        // The debugger could say that the program runs before its answer with the frames is taken, so it is not asked before that.
        let asked_before = played.pending.len();
        let listed = played.list_frames(&calls(22, 1));

        // Assert
        assert_eq!((outcome, again), (Ok(()), Err(DebugSessionError::AlreadyResuming)), "{command}");
        assert_eq!((state_before, asked_before), (paused_state(PauseReason::Step, Some(MAIN_THREAD)), 1), "{command}: only the frames are asked for");
        assert!(matches!(listed, Some(AdapterRequest::StackTrace { frame_limit: LISTED_FRAME_LIMIT, .. })), "{command}: {listed:?}");
        assert_eq!(played.session.hit_count(BreakpointId::new(1)), 1, "{command}");
        let (sequence, written) = receive_run(&mut played).expect("the debugger is asked to let the program run");
        played.answer(sequence, &written, &json!({})).expect("the debugger lets the program run");
        assert_eq!(written.command(), command);
        assert_eq!(played.session.state(), &DebugSessionState::Running, "{command}");
    }
}

/// Covers BREAKPOINT-081: the message of a breakpoint at the place of a pause is written before the program runs on, also when the debugger has to evaluate a
/// part of it first.
#[test]
fn step_when_a_message_is_still_being_evaluated_should_write_it_before_the_step() {
    // Arrange
    let action = BreakpointMessage::new("total {total}".to_owned()).ok().map(|message| BreakpointAction { message, should_go_on: true });
    let mut played = start_at_breakpoint(BreakpointSettings { action, ..BreakpointSettings::default() }).expect("the program is paused");

    // Act
    played.list_frames(&calls(22, 1)).expect("the debugger lists the frames");
    let stepped = played.run(|session| session.step(DebugStepKind::Over));
    let (sequence, evaluated) = played.receive().expect("the session evaluates the message");
    let before = (message_count(&played), played.pending.len());
    played.answer(sequence, &evaluated, &json!({"result": "3", "variablesReference": 0})).expect("the answer comes");
    let then = played.answer_next();

    // Assert
    assert_eq!((stepped, evaluated.command(), before), (Ok(()), "evaluate", (0, 1)), "only the evaluation is asked for before it is done");
    let is_written = played.events.iter().any(|event| matches!(event, DebugSessionEvent::BreakpointMessage { text } if text == "total 3"));
    assert!(is_written, "events: {:?}", played.events);
    assert_eq!(then, Some(AdapterRequest::StepOver { thread_id: MAIN_THREAD }));
    assert_eq!(played.session.state(), &DebugSessionState::Running);
}

/// Covers BREAKPOINT-081: a program that is to run on does so also when the debugger does not list the frames, and what was asked for about variables is
/// cancelled before that. When the debugger refuses then, the session is still paused and says that the variables can be asked for again.
#[test]
fn resume_when_the_debugger_refuses_the_frames_should_run_on_all_the_same() {
    // Arrange
    let mut played = start_at_breakpoint(BreakpointSettings::default()).expect("the program is paused");
    let (frames_sequence, frames_request) = played.receive().expect("the session asks for the frames");
    played.run(|session| session.list_scopes(CallFrameId::new(10))).expect("the program is paused");
    let (scopes_sequence, _) = played.receive().expect("the session asks for the scopes");

    // Act
    played.run(DebugSession::resume).expect("a paused program can run on");
    let cancelled = played.receive().map(|(_, request)| request);
    played.process.refuse(frames_sequence, frames_request.command(), "busy").expect("the client reads");
    played.deliver().expect("the refusal comes");
    played.deliver().expect("what was cancelled is over");
    let refused = played.refuse_next("no pears");

    // Assert
    assert_eq!(cancelled, Some(AdapterRequest::Cancel { request_id: scopes_sequence }));
    assert_eq!(refused, Some(AdapterRequest::Resume { thread_id: MAIN_THREAD }));
    let last: Vec<_> = played.events.iter().rev().take(2).collect();
    assert!(matches!(last.as_slice(), [DebugSessionEvent::CommandRefused { .. }, DebugSessionEvent::VariablesCancelled]), "{last:?}");
    assert_eq!(played.run(DebugSession::resume), Ok(()), "the program can be let run again");
}

/// Covers BREAKPOINT-081: a session that is stopped while a command waits for the frames ends at once, and one whose program pauses anew meanwhile forgets the
/// command, which was for the pause before.
#[test]
fn resume_when_the_pause_is_over_before_the_frames_are_there_should_be_forgotten() {
    // Arrange
    let mut stopped = start_at_breakpoint(BreakpointSettings::default()).expect("the program is paused");
    stopped.run(DebugSession::resume).expect("a paused program can run on");
    let mut paused_anew = start_at_breakpoint(BreakpointSettings::default()).expect("the program is paused");
    paused_anew.run(DebugSession::resume).expect("a paused program can run on");

    // Act
    let step = stopped.session.stop();
    stopped.take(step);
    paused_anew.report(paused(PauseReason::Requested, Some(OTHER_THREAD)));

    // Assert
    assert_eq!(stopped.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Stopped));
    assert_eq!((paused_anew.session.state(), paused_anew.session.is_resuming()), (&paused_state(PauseReason::Requested, Some(OTHER_THREAD)), false));
    paused_anew.deliver().expect("the frames of the pause before are wanted no longer");
    let written: Vec<_> = (0..3).filter_map(|_| paused_anew.receive()).map(|(_, request)| request.command().to_owned()).collect();
    assert_eq!(written, ["stackTrace", "stackTrace", "cancel"], "the debugger is not asked to let the program run");
}

/// Covers DEBUGRUN-076 and AGENTS.md rule 30: a debugger that says that the program runs and then refuses to let it run leaves it in the pause that it was in,
/// whose frames are asked for anew.
#[test]
fn resume_when_the_debugger_refuses_after_it_said_that_it_runs_should_be_paused_again() {
    let events = [("the event", DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) }), ("one left out", left_out(LeftOutEvent::Resumed))];
    for ((command, let_run), (case, event)) in run_commands().into_iter().zip(events.into_iter().cycle()) {
        // Arrange
        let mut played = PlayedSession::start_paused().expect("the program is paused");
        played.run(|session| session.step(DebugStepKind::Over)).expect("a paused program can take a step");
        played.answer_next().expect("the debugger takes the step");
        played.report(paused(PauseReason::Step, Some(MAIN_THREAD)));
        played.list_frames(&calls(22, 1)).expect("the debugger lists the frames");
        let (pauses, time) = (played.session.pause_count(), played.session.elapsed_time());

        // Act
        played.run(let_run).expect("a paused program can run on");
        let (sequence, request) = receive_run(&mut played).expect("the debugger is asked to let the program run");
        played.report(event);
        let while_running = played.session.state().clone();
        played.process.refuse(sequence, request.command(), "no pears").expect("the client reads");
        played.deliver().expect("the refusal comes");

        // Assert
        assert_eq!(while_running, DebugSessionState::Running, "{command}, {case}");
        assert_eq!(played.session.state(), &paused_state(PauseReason::Step, Some(MAIN_THREAD)), "{command}, {case}");
        assert_eq!((played.session.pause_count(), played.session.elapsed_time()), (pauses, time), "{command}, {case}");
        let is_told = matches!(played.events.last(), Some(DebugSessionEvent::CommandRefused { reason }) if reason.contains("no pears"));
        assert!(is_told, "{command}, {case}: {:?}", played.events);
        // The place that the program was to run to is forgotten, which the debugger is told first.
        let frames = receive_run(&mut played).map(|(_, next)| next);
        assert_eq!(frames, Some(AdapterRequest::StackTrace { thread_id: MAIN_THREAD, first_frame: 0, frame_limit: LISTED_FRAME_LIMIT }), "{command}, {case}");
        assert_eq!(played.run(DebugSession::resume), Ok(()), "{command}, {case}: the program can be let run again");
    }
}

/// Covers DEBUGRUN-076 and DEBUGRUN-060: a pause at an exception that comes back has its exception again, which is not told a second time.
#[test]
fn resume_when_the_debugger_refuses_at_an_exception_should_know_the_exception_again() {
    for is_known in [true, false] {
        // Arrange
        let mut played = PlayedSession::start_running().expect("the program runs");
        played.report(paused(PauseReason::Exception, Some(MAIN_THREAD)));
        played.list_frames(&calls(22, 1)).expect("the debugger lists the frames");
        let (exception_sequence, exception_request) = played.receive().expect("the session asks for the exception");
        if is_known {
            played.answer(exception_sequence, &exception_request, &thrown("the cart is empty")).expect("the debugger tells the exception");
        }
        let before = known_exception(&played);

        // Act
        played.run(DebugSession::resume).expect("a paused program can run on");
        let (sequence, request) = played.receive().expect("the debugger is asked");
        played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });
        let events_before = played.events.len();
        played.process.refuse(sequence, request.command(), "no pears").expect("the client reads");
        while !played.pending.is_empty() && matches!(played.session.state(), DebugSessionState::Running) {
            played.deliver().expect("the answer comes");
        }

        // Assert
        assert_eq!(before.is_some(), is_known);
        assert_eq!(known_exception(&played), before, "is known: {is_known}");
        let is_told_again = played.events.get(events_before..).unwrap_or_default().contains(&DebugSessionEvent::ExceptionChanged);
        assert!(!is_told_again, "events: {:?}", played.events);
        let written: Vec<_> = (0..if is_known { 1 } else { 3 }).filter_map(|_| played.receive()).map(|(_, next)| next.command().to_owned()).collect();
        let expected: &[&str] = if is_known { &["stackTrace"] } else { &["cancel", "stackTrace", "exceptionInfo"] };
        assert_eq!(written, expected, "is known: {is_known}");
    }
}

/// Covers DEBUGRUN-076: a refusal that comes when the program has paused anew by then changes nothing of that pause.
#[test]
fn resume_when_the_debugger_refuses_after_the_program_has_paused_anew_should_keep_that_pause() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    played.run(DebugSession::resume).expect("a paused program can run on");
    let (sequence, request) = played.receive().expect("the debugger is asked");
    played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });
    played.report(paused(PauseReason::Requested, Some(OTHER_THREAD)));
    let pauses = played.session.pause_count();

    // Act
    played.process.refuse(sequence, request.command(), "no pears").expect("the client reads");
    played.deliver().expect("the refusal comes");

    // Assert
    assert_eq!(played.session.state(), &paused_state(PauseReason::Requested, Some(OTHER_THREAD)));
    assert_eq!(played.session.pause_count(), pauses);
}

/// Covers DEBUGRUN-050 and DEBUGRUN-110: the session knows the name of each module by the identifier that the frames have, in one line, and none for an
/// identifier that the debugger has not told.
#[test]
fn module_name_when_the_debugger_told_of_the_module_should_return_its_name() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    let load = |id: &str, name: &str| DebugAdapterEvent::ModuleLoaded { id: id.to_owned(), name: name.to_owned(), path: String::new(), symbol_status: None };

    // Act
    played.report(load("{5f1c}", "Shop.App.dll"));
    played.report(load("{77aa}", "Shop\nCart.dll"));
    played.report(load("", "Nameless.dll"));

    // Assert
    let names = ["{5f1c}", "{77aa}", "", "{0000}"].map(|id| played.session.module_name(id));
    assert_eq!(names, [Some("Shop.App.dll"), Some("Shop Cart.dll"), None, None]);
}

/// Covers DEBUGRUN-110: a debugger that tells of modules without end does not fill the memory. Those beyond the limit stay without a name.
#[test]
fn module_name_when_the_debugger_tells_of_too_many_modules_should_know_the_first_ones() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");

    // Act
    for number in 0..=KNOWN_MODULE_LIMIT {
        let (id, name) = (number.to_string(), "Shop.App.dll".to_owned());
        played.report(DebugAdapterEvent::ModuleLoaded { id, name, path: String::new(), symbol_status: None });
    }

    // Assert
    let names = [KNOWN_MODULE_LIMIT - 1, KNOWN_MODULE_LIMIT].map(|number| played.session.module_name(&number.to_string()));
    assert_eq!(names, [Some("Shop.App.dll"), None]);
}

/// Returns the calls that a debugger reads out of the text of an exception, as the protocol writes them.
fn calls_from_text() -> Value {
    let source = json!({"name": "Cart.cs", "path": "shop/Cart.cs"});
    json!([{"id": 0, "name": "Total(Int32 price)", "line": 7, "column": 0, "endLine": 7, "endColumn": 0, "moduleId": "", "source": source}])
}

/// Starts a session whose program is paused at an exception, for which the debugger has listed [`calls_from_text`] and has told the exception. The request for
/// the calls of the stopped program waits for its answer.
fn start_at_replaced_calls() -> Option<PlayedSession> {
    let mut played = PlayedSession::start_running()?;
    played.report(paused(PauseReason::Exception, Some(MAIN_THREAD)));
    played.list_frames(&calls_from_text())?;
    let (sequence, request) = played.receive()?;
    played.answer(sequence, &request, &thrown("the cart is empty"))?;
    Some(played)
}

/// Returns the names of the calls that the session of `played` knows; `None` when it knows none.
fn known_call_names(played: &PlayedSession) -> Option<Vec<&str>> {
    let PausedFrames::Listed { frames, .. } = played.session.frames() else { return None };
    Some(frames.iter().map(|frame| frame.name.as_str()).collect())
}

/// Covers DEBUGRUN-129: until the calls of the stopped program are known, none are, and when the debugger refuses to list them, those of the text stay.
#[test]
fn handle_answer_when_the_calls_of_the_stopped_program_are_refused_should_keep_those_of_the_text() {
    // Arrange
    let mut played = start_at_replaced_calls().expect("the program is paused");

    // Act
    let before = played.session.frames().clone();
    let request = played.refuse_next("the calls cannot be read");

    // Assert
    assert_eq!(before, PausedFrames::Unknown);
    assert_eq!(request, Some(AdapterRequest::StackTrace { thread_id: MAIN_THREAD, first_frame: 1, frame_limit: LISTED_FRAME_LIMIT - 1 }));
    assert_eq!(known_call_names(&played), Some(vec!["Total(Int32 price)"]));
}

/// Covers DEBUGRUN-129: a refusal of the first request is told as at every pause, and nothing more is asked.
#[test]
fn handle_answer_when_the_first_request_for_calls_at_an_exception_is_refused_should_ask_no_more() {
    // Arrange
    let mut played = PlayedSession::start_running().expect("the program runs");
    played.report(paused(PauseReason::Exception, Some(MAIN_THREAD)));

    // Act
    let request = played.refuse_next("the calls cannot be read");

    // Assert
    assert!(matches!(request, Some(AdapterRequest::StackTrace { first_frame: 0, .. })), "{request:?}");
    assert!(matches!(played.session.frames(), PausedFrames::Refused { .. }), "{:?}", played.session.frames());
    assert_eq!(played.pending.len(), 1, "only the exception is waited for");
}

/// Covers DEBUGRUN-129 and DEBUGRUN-027: when the program runs on before the debugger has listed the calls, its answer says nothing of the next pause, also one
/// at an exception.
#[test]
fn handle_event_when_the_program_runs_on_before_its_calls_are_known_should_forget_the_search() {
    // Arrange
    let mut played = start_at_replaced_calls().expect("the program is paused");
    let (sequence, request) = played.receive().expect("the session asks for the calls of the stopped program");

    // Act
    played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });
    played.report(paused(PauseReason::Exception, Some(MAIN_THREAD)));
    let late = json!({"stackFrames": [{"id": 3, "name": "Late()", "line": 0, "column": 0}], "totalFrames": 4});
    let is_answered = played.answer(sequence, &request, &late).is_some();
    let after_the_late_answer = played.session.frames().clone();
    let next = played.process.receive_request().map(|(_, asked)| asked);

    // Assert
    assert_eq!((is_answered, after_the_late_answer), (true, PausedFrames::Unknown));
    assert!(matches!(next, Some(AdapterRequest::Cancel { .. } | AdapterRequest::StackTrace { first_frame: 0, .. })), "{next:?}");
}

/// Covers DEBUGRUN-129: a Continue that the debugger refuses leaves the program in the pause, and its calls become known all the same. Stop Debugging ends the
/// session while they are waited for.
#[test]
fn handle_answer_when_a_command_comes_before_the_calls_are_known_should_know_them_only_while_paused() {
    // Arrange
    let mut resumed = start_at_replaced_calls().expect("the program is paused");
    let mut stopped = start_at_replaced_calls().expect("the program is paused");
    let source = json!({"name": "Cart.cs", "path": "shop/Cart.cs"});
    let call = json!({"id": 1, "name": "Total()", "line": 7, "column": 9, "endLine": 7, "endColumn": 20, "moduleId": "shop", "source": source});

    // Act
    let is_resuming = resumed.run(DebugSession::resume);
    let listed = resumed.list_frames(&json!([call]));
    let refused = resumed.refuse_next("not now");
    let stopping = stopped.session.stop();
    stopped.take(stopping);
    let has_answered = stopped.deliver();

    // Assert
    assert_eq!((is_resuming, listed.is_some(), refused), (Ok(()), true, Some(AdapterRequest::Resume { thread_id: MAIN_THREAD })));
    assert_eq!(known_call_names(&resumed), Some(vec!["Total()"]));
    assert_eq!((has_answered, stopped.session.frames()), (Some(()), &PausedFrames::Unknown));
    assert_eq!(stopped.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Stopped));
}

/// Covers DEBUGRUN-129 with BREAKPOINT-081: a command that lets the program run from an exception does not wait for the search for its calls, because there is
/// no breakpoint to look at, also when one is set on that line. The search ends with the pause.
#[test]
fn resume_when_the_calls_of_the_stopped_program_are_searched_should_be_asked_at_once() {
    for (command, let_run) in run_commands() {
        // Arrange
        let mut played = PlayedSession::start_running().expect("the program runs");
        let step = played.session.set_breakpoints(cart(), plain_breakpoints([7]));
        played.take(step);
        played.answer_breakpoints(&json!([{"id": 1, "line": 7, "endLine": 7, "verified": true}])).expect("the debugger takes the breakpoint");
        played.report(paused(PauseReason::Exception, Some(MAIN_THREAD)));
        played.list_frames(&calls_from_text()).expect("the debugger lists the calls of the text");
        let (exception_sequence, exception_request) = played.receive().expect("the session asks for the exception");
        played.answer(exception_sequence, &exception_request, &thrown("the cart is empty")).expect("the debugger tells the exception");
        let (_, search) = played.receive().expect("the session asks for the calls of the stopped program");

        // Act
        let outcome = played.run(let_run);
        // The answer to the search comes last.
        played.pending.rotate_left(1);
        let (sequence, written) = receive_run(&mut played).expect("the debugger is asked to let the program run");
        played.answer(sequence, &written, &json!({})).expect("the debugger lets the program run");
        let is_search_over = played.deliver();

        // Assert
        assert!(matches!(search, AdapterRequest::StackTrace { first_frame: 1, .. }), "{command}: {search:?}");
        assert_eq!((outcome, written.command(), is_search_over), (Ok(()), command, Some(())));
        assert_eq!((played.session.state(), played.session.frames()), (&DebugSessionState::Running, &PausedFrames::Unknown), "{command}");
        assert_eq!(played.session.hit_counts().count(), 0, "{command}");
    }
}

/// Covers DEBUGRUN-129 with BREAKPOINT-081: calls that look like those of a text are searched for at an exception only. At a breakpoint they are the ones that
/// a command waits for, so the hit counts and the program runs on after the first answer.
#[test]
fn resume_when_the_calls_at_a_breakpoint_look_like_those_of_a_text_should_wait_for_one_answer() {
    // Arrange
    let mut played = start_at_breakpoint(BreakpointSettings::default()).expect("the program is paused");
    played.run(DebugSession::resume).expect("a paused program can run on");
    let source = json!({"name": "Cart.cs", "path": "shop/Cart.cs"});
    let call = json!({"id": 0, "name": "Total()", "line": 22, "column": 0, "endLine": 22, "endColumn": 0, "moduleId": "", "source": source});

    // Act
    played.list_frames(&json!([call])).expect("the debugger lists the frames");
    let next = played.answer_next();

    // Assert
    assert_eq!(next, Some(AdapterRequest::Resume { thread_id: MAIN_THREAD }));
    assert_eq!(played.session.hit_count(BreakpointId::new(1)), 1);
    assert_eq!(played.session.state(), &DebugSessionState::Running);
}

/// Starts a session whose program is paused on [`MAIN_THREAD`] and has [`OTHER_THREAD`] besides, both listed.
fn start_paused_with_two_threads() -> Option<PlayedSession> {
    let mut played = PlayedSession::start_paused()?;
    played.run(DebugSession::list_threads).ok()?;
    let (sequence, request) = played.receive()?;
    let threads = json!({"threads": [{"id": MAIN_THREAD, "name": "Main Thread"}, {"id": OTHER_THREAD, "name": "Left\nWing"}]});
    played.answer(sequence, &request, &threads)?;
    Some(played)
}

/// Covers DEBUGRUN-168: the threads of a paused program are asked for once in a pause and kept in the debugger's order, each name in one line, until the
/// program runs on.
#[test]
fn list_threads_when_the_program_is_paused_should_keep_them_until_it_runs_on() {
    // Arrange
    let mut running = PlayedSession::start_running().expect("the program runs");
    let refused = running.run(DebugSession::list_threads);

    // Act
    let mut played = start_paused_with_two_threads().expect("the threads are listed");
    let listed: Vec<(DebuggedThreadId, String)> = played.session.listed_threads().iter().map(|thread| (thread.id, thread.name.clone())).collect();
    let (is_asked_again, is_told) = (played.session.should_list_threads(), played.events.contains(&DebugSessionEvent::ThreadsChanged));
    played.report(DebugAdapterEvent::Resumed { thread_id: Some(MAIN_THREAD) });

    // Assert
    assert_eq!(refused, Err(DebugSessionError::NotPaused { state: DebugSessionState::Running }));
    assert_eq!(listed, [(MAIN_THREAD, "Main Thread".to_owned()), (OTHER_THREAD, "Left Wing".to_owned())]);
    assert_eq!((is_asked_again, is_told), (false, true));
    assert_eq!((played.session.listed_threads().len(), played.session.current_thread()), (0, None));
}

/// Covers DEBUGRUN-168: a debugger that lists more threads than the limit has the first ones kept, and one that refuses leaves none.
#[test]
fn list_threads_when_the_debugger_lists_too_many_or_refuses_should_keep_what_is_allowed() {
    // Arrange
    let mut played = PlayedSession::start_paused().expect("the program is paused");
    let mut refusing = PlayedSession::start_paused().expect("the program is paused");
    let many: Vec<Value> = (0..=LISTED_THREAD_LIMIT).map(|number| json!({"id": number, "name": ""})).collect();

    // Act
    played.run(DebugSession::list_threads).expect("the program is paused");
    let (sequence, request) = played.receive().expect("the threads are asked for");
    played.answer(sequence, &request, &json!({ "threads": many })).expect("the answer comes");
    refusing.run(DebugSession::list_threads).expect("the program is paused");
    let refused = refusing.refuse_next("no");

    // Assert
    assert_eq!(played.session.listed_threads().len(), LISTED_THREAD_LIMIT);
    assert_eq!((refused, refusing.session.listed_threads().len()), (Some(AdapterRequest::Threads), 0));
    assert_eq!(refusing.session.current_thread(), Some(MAIN_THREAD));
}

/// Covers DEBUGRUN-168: the choice of a thread has its calls listed in the same pause, and the next step is one of it.
#[test]
fn choose_thread_when_another_one_is_listed_should_list_its_calls_and_step_by_it() {
    // Arrange
    let mut played = start_paused_with_two_threads().expect("the threads are listed");
    let pause_count = played.session.pause_count();

    // Act
    let chosen = played.run(|session| session.choose_thread(OTHER_THREAD));
    let while_listing = (played.session.frames().clone(), played.run(|session| session.choose_thread(MAIN_THREAD)));
    let asked = played.list_frames(&json!([{"id": 7, "name": "Wing.Fly()", "line": 0, "column": 0}]));
    let is_listed = matches!(played.session.frames(), PausedFrames::Listed { frames, .. } if frames.len() == 1);
    let threads = (played.session.current_thread(), played.session.stopped_thread(), played.session.has_chosen_thread());
    let stepped = played.run(|session| session.step(DebugStepKind::Over));
    let step = played.receive().map(|(_, request)| request);

    // Assert
    assert_eq!((chosen, stepped), (Ok(()), Ok(())));
    assert_eq!(while_listing, (PausedFrames::Unknown, Err(DebugSessionError::StillListingCalls)));
    assert_eq!(asked, Some(AdapterRequest::StackTrace { thread_id: OTHER_THREAD, first_frame: 0, frame_limit: LISTED_FRAME_LIMIT }));
    assert!(is_listed, "{:?}", played.session.frames());
    assert_eq!(threads, (Some(OTHER_THREAD), Some(MAIN_THREAD), true));
    assert_eq!(played.session.pause_count(), pause_count);
    assert_eq!(step, Some(AdapterRequest::StepOver { thread_id: OTHER_THREAD }));
}

/// Covers DEBUGRUN-168: a thread that the debugger has not listed cannot be chosen, the current one changes nothing, and nothing can be chosen while the
/// program runs.
#[test]
fn choose_thread_when_there_is_nothing_to_choose_should_ask_the_debugger_nothing() {
    // Arrange
    let mut running = PlayedSession::start_running().expect("the program runs");
    let mut played = start_paused_with_two_threads().expect("the threads are listed");
    let unknown = DebuggedThreadId::new(5);
    let event_count = played.events.len();

    // Act
    let while_running = running.run(|session| session.choose_thread(MAIN_THREAD));
    let of_unknown = played.run(|session| session.choose_thread(unknown));
    let of_current = played.run(|session| session.choose_thread(MAIN_THREAD));

    // Assert
    assert_eq!(while_running, Err(DebugSessionError::NotPaused { state: DebugSessionState::Running }));
    assert_eq!((of_unknown, of_current), (Err(DebugSessionError::NoSuchThread { thread_id: unknown }), Ok(())));
    assert_eq!((played.pending.len(), played.events.len(), played.session.has_chosen_thread()), (0, event_count, false));
}

/// Covers DEBUGRUN-168 with DEBUGRUN-076: when the debugger says that the program runs and then refuses the step, the program is in the pause of before with
/// the thread that was chosen.
#[test]
fn step_when_the_debugger_refuses_it_after_all_should_keep_the_chosen_thread() {
    // Arrange
    let mut played = start_paused_with_two_threads().expect("the threads are listed");
    played.run(|session| session.choose_thread(OTHER_THREAD)).expect("the thread is listed");
    played.list_frames(&json!([])).expect("the calls are asked for");

    // Act
    played.run(|session| session.step(DebugStepKind::Over)).expect("the program is paused");
    played.report(DebugAdapterEvent::Resumed { thread_id: Some(OTHER_THREAD) });
    played.refuse_next("no");
    let asked = played.list_frames(&json!([]));

    // Assert
    assert_eq!(played.session.current_thread(), Some(OTHER_THREAD));
    assert_eq!(asked, Some(AdapterRequest::StackTrace { thread_id: OTHER_THREAD, first_frame: 0, frame_limit: LISTED_FRAME_LIMIT }));
}
