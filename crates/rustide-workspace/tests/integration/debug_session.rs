//! Integration tests for [`DebugSession`] with a debugger that answers by itself: whole sessions, driven as whoever owns one drives it, by bringing the
//! session each answer it waits for and each event of the debugger (specs/debugger/running-and-stepping.md).

use std::{
    collections::{BTreeMap, VecDeque},
    mem,
    time::Duration,
};

use async_channel::Receiver;
use rustide_debug_adapter::{
    AdapterRequest, BreakpointLine, CallFrameId, DebugAdapterClient, DebugAdapterEvent, DebuggedThreadId, LaunchRequest, OutputCategory, PauseReason,
    SourceFile, VariableScope, VariableSetId,
    fixtures::{FakeDebugAdapter, FakeDebuggedProgram},
};
use rustide_workspace::{
    BreakpointBinding, DebugSession, DebugSessionEnd, DebugSessionEvent, DebugSessionState, DebugSessionStep, DebugStepKind, FinishedPlan, LateEnvironment,
    PausedFrames, PendingDebugAnswer, SessionBreakpoint, fixtures::plain_breakpoints,
};
use serde_json::json;

/// Returns the program that the sessions of these tests debug, pausing at its first statement when `should_stop_at_entry` says so.
fn launch(should_stop_at_entry: bool) -> LaunchRequest {
    LaunchRequest {
        program: "Shop.App.dll".to_owned(),
        arguments: Vec::new(),
        working_directory: "shop".to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    }
}

/// A session with what its owner keeps: the debugger's events, the answers the session waits for, and what happened so far.
pub(crate) struct DrivenSession {
    /// The fake debugger, which also says how long a wait for the session's debugger may take.
    pub(crate) fake_adapter: FakeDebugAdapter,
    /// The session.
    pub(crate) session: DebugSession,
    /// Where the debugger's events arrive.
    adapter_events: Receiver<DebugAdapterEvent>,
    /// The answers the session waits for, oldest first.
    pending: VecDeque<PendingDebugAnswer>,
    /// What happened in the session so far, in order.
    pub(crate) events: Vec<DebugSessionEvent>,
    /// The plans that ended so far, in order.
    pub(crate) finished_plans: Vec<FinishedPlan>,
    /// Whether the session wants somebody to look whether the program stands still.
    pub(crate) should_look: bool,
}

impl DrivenSession {
    /// Starts a session that debugs `launch` with `client`: a client of `fake_adapter`, or one of a real debugger, for which `fake_adapter` only says
    /// how long a wait may take.
    pub(crate) fn start(fake_adapter: FakeDebugAdapter, client: DebugAdapterClient, launch: LaunchRequest) -> Self {
        let (session, step) = DebugSession::start(client, launch);
        let adapter_events = session.adapter_events();
        let mut driven =
            Self { fake_adapter, session, adapter_events, pending: VecDeque::new(), events: Vec::new(), finished_plans: Vec::new(), should_look: false };
        driven.take(step);
        driven
    }

    /// Keeps what `step` holds.
    pub(crate) fn take(&mut self, step: DebugSessionStep) {
        self.pending.extend(step.pending);
        self.events.extend(step.events);
        self.finished_plans.extend(step.finished_plans);
        self.should_look |= step.should_look_for_standstill;
    }

    /// Brings the session every answer it waits for, and nothing of what the debugger reports. It ends early when an answer does not come.
    pub(crate) fn settle(&mut self) {
        while let Some(pending) = self.pending.pop_front() {
            let Some(answer) = self.fake_adapter.wait_for(pending.answer()) else { return };
            let step = self.session.handle_answer(answer);
            self.take(step);
        }
    }

    /// Looks whether the program stands still, as whoever owns the session does when the time for it has come, and brings the session the answer. Returns
    /// whether the session wanted that.
    pub(crate) fn look_for_standstill(&mut self, processor_time: Option<Duration>) -> bool {
        let is_wanted = mem::take(&mut self.should_look);
        let step = self.session.look_for_standstill(processor_time);
        self.take(step);
        self.settle();
        is_wanted
    }

    /// Brings the session the answers it waits for and the debugger's events until `is_met` holds, and returns whether it came to hold before the debugger
    /// had nothing more to say.
    pub(crate) fn drive_until(&mut self, is_met: impl Fn(&DebugSession) -> bool) -> bool {
        self.drive(|driven| is_met(&driven.session))
    }

    /// Brings the session the answers it waits for and the debugger's events until something happened in it that `is_wanted` holds for, and returns
    /// whether that came before the debugger had nothing more to say.
    pub(crate) fn drive_until_happened(&mut self, is_wanted: impl Fn(&DebugSessionEvent) -> bool) -> bool {
        self.drive(|driven| driven.events.iter().any(&is_wanted))
    }

    /// Brings the session the answers it waits for and the debugger's events until `is_met` holds, and returns whether it came to hold before the
    /// debugger had nothing more to say.
    pub(crate) fn drive(&mut self, is_met: impl Fn(&Self) -> bool) -> bool {
        loop {
            if is_met(self) {
                return true;
            }
            let step = if let Some(pending) = self.pending.pop_front() {
                let Some(answer) = self.fake_adapter.wait_for(pending.answer()) else { return false };
                self.session.handle_answer(answer)
            } else {
                let Some(event) = self.fake_adapter.next_event(&self.adapter_events) else { return false };
                self.session.handle_event(event)
            };
            self.take(step);
        }
    }

    /// Waits until nothing is left of the session's debugger, and returns whether the session came to say so in time.
    pub(crate) fn wait_until_debugger_is_gone(&self) -> bool {
        self.fake_adapter.wait_until(|| self.session.is_debugger_gone())
    }
}

/// Covers DEBUGRUN-144: the variables that are there when the debugger was started are the program's, in place of those of the same names. Without any the
/// program gets its own.
#[test]
fn set_late_environment_when_the_variables_come_with_the_debugger_should_give_them_to_the_program() {
    let variables = |pairs: &[(&str, &str)]| pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect::<BTreeMap<_, _>>();
    let own = [("KEPT", "1"), ("REPLACED", "1")];
    for (late, expected) in
        [(Some(variables(&[("REPLACED", "2"), ("ADDED", "2")])), variables(&[("KEPT", "1"), ("REPLACED", "2"), ("ADDED", "2")])), (None, variables(&own))]
    {
        // Arrange
        let fake_adapter = FakeDebugAdapter::answering();
        let client = fake_adapter.client();
        let program = fake_adapter.next_program().expect("the client starts its debugger");
        let mut driven = DrivenSession::start(fake_adapter, client, LaunchRequest { environment: variables(&own), ..launch(false) });
        let environment = LateEnvironment::default();

        // Act
        driven.session.set_late_environment(LateEnvironment::clone(&environment));
        let is_put = late.is_none_or(|values| environment.set(values).is_ok());
        let has_started = driven.drive_until(|session| session.state() == &DebugSessionState::Running);

        // Assert
        assert!(is_put && has_started, "expected: {expected:?}");
        let asked = |request| if let AdapterRequest::Launch(asked) = request { Some(asked.environment) } else { None };
        assert_eq!(program.requests().into_iter().find_map(asked), Some(expected));
    }
}

/// Covers DEBUGRUN-001, DEBUGRUN-006, DEBUGRUN-020, DEBUGRUN-023 and DEBUGRUN-024: a program is started, paused, let run on, writes a line and ends by
/// itself, and the session follows the debugger through each state.
#[test]
fn debug_session_when_a_program_is_started_paused_resumed_and_ends_should_follow_the_debugger() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    let program = fake_adapter.next_program().expect("the client starts its debugger");
    let mut driven = DrivenSession::start(fake_adapter, client, launch(false));

    // Act
    let has_started = driven.drive_until(|session| session.state() == &DebugSessionState::Running);
    let paused = driven.session.pause().map(|step| driven.take(step));
    let has_paused = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Paused { .. }));
    let while_paused = driven.session.state().clone();
    let resumed = driven.session.resume().map(|step| driven.take(step));
    let has_resumed = driven.drive_until(|session| session.state() == &DebugSessionState::Running);
    program.write("stdout", "3 items\n");
    program.exit(3);
    let has_ended = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)));

    // Assert
    assert_eq!((has_started, has_paused, has_resumed, has_ended), (true, true, true, true));
    assert_eq!((paused, resumed), (Ok(()), Ok(())));
    let thread_id = DebuggedThreadId::new(1);
    assert_eq!(while_paused, DebugSessionState::Paused { reason: PauseReason::Requested, thread_id: Some(thread_id), text: None });
    assert_eq!(driven.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: Some(3) }));
    assert_eq!((driven.session.process_name(), driven.session.process_id(), driven.session.pause_count()), (Some("Shop.App.dll"), Some(4242), 1));
    let output = DebugSessionEvent::Output { category: OutputCategory::StandardOutput, text: "3 items\n".to_owned() };
    assert!(driven.events.contains(&output), "events: {:?}", driven.events);
    let asked = [
        AdapterRequest::initialize(),
        AdapterRequest::Launch(launch(false)),
        AdapterRequest::ConfigurationDone,
        AdapterRequest::Pause { thread_id },
        AdapterRequest::Resume { thread_id },
    ];
    // The session asks for the threads first when it is told to pause before the debugger named one, which depends on how fast the debugger is, and for
    // the frames after each pause.
    let is_of_the_program = |request: &AdapterRequest| !matches!(request, AdapterRequest::Threads | AdapterRequest::StackTrace { .. });
    let asked_of_the_program: Vec<AdapterRequest> = program.requests().into_iter().filter(is_of_the_program).collect();
    assert_eq!(asked_of_the_program, asked);
}

/// Covers DEBUGRUN-021 as far as the session goes: a program that is to stop at its first statement is paused there.
#[test]
fn debug_session_when_the_program_is_to_stop_at_its_entry_should_be_paused_there() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    let mut driven = DrivenSession::start(fake_adapter, client, launch(true));

    // Act
    let has_paused = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Paused { .. }));

    // Assert
    assert!(has_paused, "state: {:?}", driven.session.state());
    let expected = DebugSessionState::Paused { reason: PauseReason::Entry, thread_id: Some(DebuggedThreadId::new(1)), text: None };
    assert_eq!(driven.session.state(), &expected);
}

/// Covers DEBUGRUN-026 and DEBUGRUN-077, with open question 6: a debugger that cannot be started ends the session as not started; the session has not
/// begun, and never says that the program ran.
#[test]
fn debug_session_when_the_debugger_cannot_be_started_should_end_as_not_started() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.fail_next_start();
    let client = fake_adapter.client();
    let mut driven = DrivenSession::start(fake_adapter, client, launch(false));

    // Act
    let has_ended = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)));

    // Assert
    assert!(has_ended, "state: {:?}", driven.session.state());
    assert!(
        matches!(driven.session.state(), DebugSessionState::Ended(DebugSessionEnd::DebuggerNotStarted { reason }) if reason.contains("told to fail this start")),
        "state: {:?}",
        driven.session.state()
    );
    assert_eq!(driven.events, [DebugSessionEvent::StateChanged]);
    assert_eq!((driven.session.process_id(), driven.session.has_begun()), (None, false));
}

/// Covers DEBUGRUN-026: a debugger that does not answer in time ends the session as failed. Only the request that hands it the program stays unanswered,
/// and the time limit is short only from then on, so that no answer has to be faster than a short limit.
#[test]
fn debug_session_when_the_debugger_does_not_answer_should_end_as_failed() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.leave_unanswered("launch");
    let client = fake_adapter.client();
    let mut driven = DrivenSession::start(fake_adapter, client.clone(), launch(false));
    let has_begun = driven.drive_until(DebugSession::has_begun);
    client.set_answer_time_limit(Duration::from_millis(20));

    // Act
    let has_ended = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)));

    // Assert
    assert!(has_begun && has_ended, "state: {:?}", driven.session.state());
    assert!(
        matches!(driven.session.state(), DebugSessionState::Ended(DebugSessionEnd::DebuggerFailed { reason }) if reason.contains("launch")),
        "state: {:?}",
        driven.session.state()
    );
}

/// Covers DEBUGRUN-026: a debugger that breaks down while the program runs ends the session as failed.
#[test]
fn debug_session_when_the_debugger_breaks_down_should_end_as_failed() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    let program = fake_adapter.next_program().expect("the client starts its debugger");
    let mut driven = DrivenSession::start(fake_adapter, client, launch(false));
    let has_started = driven.drive_until(|session| session.state() == &DebugSessionState::Running);

    // Act
    program.crash();
    let has_ended = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)));

    // Assert
    assert_eq!((has_started, has_ended), (true, true));
    assert!(matches!(driven.session.state(), DebugSessionState::Ended(DebugSessionEnd::DebuggerFailed { .. })), "state: {:?}", driven.session.state());
}

/// Starts a session whose program runs, ends it with `end`, and returns three things: whether the session said that its debugger was gone while the
/// program ran, how the session ended, and whether it came to say that its debugger was gone after that; `None` when no debugger is started.
fn gone_around_the_end(end: impl FnOnce(&mut DrivenSession, &FakeDebuggedProgram)) -> Option<(bool, Option<DebugSessionEnd>, bool)> {
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    let program = fake_adapter.next_program()?;
    let mut driven = DrivenSession::start(fake_adapter, client, launch(false));
    let has_started = driven.drive_until(|session| session.state() == &DebugSessionState::Running);
    let was_gone_while_running = !has_started || driven.session.is_debugger_gone();
    end(&mut driven, &program);
    let has_ended = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)));
    let how = match driven.session.state() {
        DebugSessionState::Ended(how) => Some(how.clone()),
        DebugSessionState::Starting | DebugSessionState::Running | DebugSessionState::Paused { .. } => None,
    };
    Some((was_gone_while_running, how, has_ended && driven.wait_until_debugger_is_gone()))
}

/// Covers DEBUGRUN-029 and DEBUGRUN-022: the session that Stop Debugging ended says that nothing is left of its debugger, and did not say so while the
/// program ran.
#[test]
fn is_debugger_gone_when_the_session_was_stopped_should_say_gone_then_and_not_before() {
    // Act
    let outcome = gone_around_the_end(|driven, _| {
        let stopped = driven.session.stop();
        driven.take(stopped);
    });

    // Assert
    let (was_gone_while_running, how, is_gone) = outcome.expect("the client starts its debugger");
    assert!(!was_gone_while_running, "the debugger of a running program is not gone");
    assert_eq!(how, Some(DebugSessionEnd::Stopped));
    assert!(is_gone, "nothing is left of the debugger of an ended session");
}

/// Covers DEBUGRUN-029 and DEBUGRUN-023: the session whose program ended by itself says that nothing is left of its debugger.
#[test]
fn is_debugger_gone_when_the_program_ended_by_itself_should_say_gone() {
    // Act
    let outcome = gone_around_the_end(|_, program| program.exit(3));

    // Assert
    let (was_gone_while_running, how, is_gone) = outcome.expect("the client starts its debugger");
    assert!(!was_gone_while_running, "the debugger of a running program is not gone");
    assert_eq!(how, Some(DebugSessionEnd::Exited { exit_code: Some(3) }));
    assert!(is_gone, "nothing is left of the debugger of an ended session");
}

/// Covers DEBUGRUN-029 and DEBUGRUN-026: the session whose debugger broke down says that nothing is left of that debugger.
#[test]
fn is_debugger_gone_when_the_debugger_broke_down_should_say_gone() {
    // Act
    let outcome = gone_around_the_end(|_, program| program.crash());

    // Assert
    let (was_gone_while_running, how, is_gone) = outcome.expect("the client starts its debugger");
    assert!(!was_gone_while_running, "the debugger of a running program is not gone");
    assert!(matches!(how, Some(DebugSessionEnd::DebuggerFailed { .. })), "unexpected end: {how:?}");
    assert!(is_gone, "nothing is left of the debugger of an ended session");
}

/// Covers DEBUGRUN-021 and DEBUGRUN-030: a program that is started to pause at its first statement pauses there, and a step from there ends in the next
/// pause, which the session counts.
#[test]
fn debug_session_when_the_program_pauses_at_its_first_statement_and_takes_a_step_should_pause_again_after_the_step() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    let program = fake_adapter.next_program().expect("the client starts its debugger");
    let mut driven = DrivenSession::start(fake_adapter, client, launch(true));

    // Act
    let has_paused_at_entry = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Paused { .. }));
    let at_entry = driven.session.state().clone();
    let stepped = driven.session.step(DebugStepKind::Over).map(|step| driven.take(step));
    let has_paused_after_step = driven.drive_until(|session| session.pause_count() == 2 && matches!(session.state(), DebugSessionState::Paused { .. }));

    // Assert
    assert_eq!((has_paused_at_entry, stepped, has_paused_after_step), (true, Ok(()), true));
    let thread_id = DebuggedThreadId::new(1);
    assert_eq!(at_entry, DebugSessionState::Paused { reason: PauseReason::Entry, thread_id: Some(thread_id), text: None });
    assert_eq!(driven.session.state(), &DebugSessionState::Paused { reason: PauseReason::Step, thread_id: Some(thread_id), text: None });
    assert!(program.requests().contains(&AdapterRequest::StepOver { thread_id }), "requests: {:?}", program.requests());
}

/// Covers DEBUGRUN-050 and DEBUGRUN-043: when the program pauses, the session comes to know the frames that the debugger lists, and forgets them when the
/// program runs on.
#[test]
fn debug_session_when_the_program_pauses_should_know_the_frames_until_it_runs_on() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let source = json!({"name": "Cart.cs", "path": "shop/Cart.cs"});
    fake_adapter.set_frames(vec![
        json!({"id": 10, "name": "Shop.App.Cart.Total()", "line": 22, "column": 9, "endLine": 22, "endColumn": 30, "moduleId": "m", "source": source}),
        json!({"id": 11, "name": "System.Environment.CallEntryPoint()", "line": 0, "column": 0, "endLine": 0, "endColumn": 0, "moduleId": ""}),
    ]);
    let client = fake_adapter.client();
    let mut driven = DrivenSession::start(fake_adapter, client, launch(true));

    // Act
    let has_listed = driven.drive_until(|session| matches!(session.frames(), PausedFrames::Listed { .. }));
    let while_paused = driven.session.frames().clone();
    let resumed = driven.session.resume().map(|step| driven.take(step));
    let has_run_on = driven.drive_until(|session| session.state() == &DebugSessionState::Running);

    // Assert
    assert_eq!((has_listed, resumed, has_run_on), (true, Ok(()), true));
    let names = match while_paused {
        PausedFrames::Listed { frames, total_count } => (frames.into_iter().map(|frame| frame.name).collect::<Vec<String>>(), total_count),
        PausedFrames::Unknown | PausedFrames::Refused { .. } => (Vec::new(), None),
    };
    assert_eq!(names, (vec!["Shop.App.Cart.Total()".to_owned(), "System.Environment.CallEntryPoint()".to_owned()], Some(2)));
    assert_eq!(driven.session.frames(), &PausedFrames::Unknown);
    assert!(driven.events.contains(&DebugSessionEvent::FramesChanged), "events: {:?}", driven.events);
}

/// Covers BREAKPOINT-004 and BREAKPOINT-013: breakpoints that were set before the session started are told to the debugger before the program runs and
/// are bound once it does; one that is set while the program runs is bound at once; and when the session ends, nothing is known of them any more.
#[test]
fn debug_session_when_breakpoints_are_set_before_and_during_the_session_should_know_where_they_are_bound() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    let program = fake_adapter.next_program().expect("the client starts its debugger");
    let mut driven = DrivenSession::start(fake_adapter, client, launch(false));
    let cart = SourceFile { name: "Cart.cs".to_owned(), path: "shop/Cart.cs".to_owned() };
    let till = SourceFile { name: "Till.cs".to_owned(), path: "shop/Till.cs".to_owned() };
    let bound = |line: u32| SessionBreakpoint { line, binding: BreakpointBinding::Bound { line } };
    let are_bound = |session: &DebugSession, path: &str, count: usize| {
        let breakpoints = session.breakpoints_of(path);
        breakpoints.len() == count && breakpoints.iter().all(|breakpoint| matches!(breakpoint.binding, BreakpointBinding::Bound { .. }))
    };

    // Act
    let before = driven.session.set_breakpoints(cart.clone(), plain_breakpoints([22, 9]));
    driven.take(before);
    let has_bound_the_first = driven.drive_until(|session| are_bound(session, "shop/Cart.cs", 2));
    let while_running = driven.session.state().clone();
    let during = driven.session.set_breakpoints(till.clone(), plain_breakpoints([30]));
    driven.take(during);
    let has_bound_the_second = driven.drive_until(|session| are_bound(session, "shop/Till.cs", 1));
    let first = driven.session.breakpoints_of("shop/Cart.cs").to_vec();
    let second = driven.session.breakpoints_of("shop/Till.cs").to_vec();
    program.exit(0);
    let has_ended = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)));

    // Assert
    assert_eq!((has_bound_the_first, has_bound_the_second, has_ended), (true, true, true));
    assert_eq!(while_running, DebugSessionState::Running);
    assert_eq!((first, second), (vec![bound(22), bound(9)], vec![bound(30)]));
    assert_eq!(driven.session.breakpoints().count(), 0);
    let requests = program.requests();
    let position = |wanted: &AdapterRequest| requests.iter().position(|request| request == wanted);
    let plain = |line: u32| BreakpointLine { line, condition: None };
    let told_first = position(&AdapterRequest::SetBreakpoints { source: cart, breakpoints: vec![plain(22), plain(9)] });
    let let_go = position(&AdapterRequest::ConfigurationDone);
    assert!(told_first.is_some() && told_first < let_go, "requests: {requests:?}");
    assert!(position(&AdapterRequest::SetBreakpoints { source: till, breakpoints: vec![plain(30)] }) > let_go, "requests: {requests:?}");
}

/// Covers VARIABLES-004 and VARIABLES-010: while the program is paused, the scopes of a frame and the variables of a scope are listed as the debugger
/// gives them.
#[test]
fn debug_session_when_the_program_is_paused_should_list_the_scopes_of_a_frame_and_their_variables() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let variable = |name: &str, value: &str| json!({"name": name, "value": value, "type": "int", "evaluateName": name, "variablesReference": 0});
    fake_adapter.set_variables(1, vec![variable("price", "21"), variable("total", "0")]);
    let client = fake_adapter.client();
    let mut driven = DrivenSession::start(fake_adapter, client, launch(true));
    let frame_id = CallFrameId::new(0);
    let locals = VariableSetId::from_reference(1).expect("a reference that is not zero names a set");

    // Act
    let has_paused = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Paused { .. }));
    let asked_scopes = driven.session.list_scopes(frame_id).map(|step| driven.take(step));
    let has_scopes = driven.drive_until_happened(|event| matches!(event, DebugSessionEvent::ScopesListed { .. }));
    let asked_variables = driven.session.list_variables(locals, 0, 0).map(|step| driven.take(step));
    let has_variables = driven.drive_until_happened(|event| matches!(event, DebugSessionEvent::VariablesListed { .. }));

    // Assert
    assert_eq!((has_paused, has_scopes, has_variables), (true, true, true));
    assert_eq!((asked_scopes, asked_variables), (Ok(()), Ok(())));
    let scope = VariableScope { name: "Locals".to_owned(), variables: Some(locals), named_count: Some(2) };
    assert!(driven.events.contains(&DebugSessionEvent::ScopesListed { frame_id, scopes: Ok(vec![scope]) }), "events: {:?}", driven.events);
    let listed: Vec<(String, String)> = driven
        .events
        .iter()
        .filter_map(|event| if let DebugSessionEvent::VariablesListed { variables: Ok(variables), .. } = event { Some(variables.clone()) } else { None })
        .flatten()
        .map(|listed_variable| (listed_variable.name, listed_variable.value))
        .collect();
    assert_eq!(listed, [("price".to_owned(), "21".to_owned()), ("total".to_owned(), "0".to_owned())]);
}
