//! End-to-end tests of what the settings of breakpoints do, with the real debugger and the .NET SDK (BREAKPOINT-081 to BREAKPOINT-086). They need what
//! [`crate::real_debugger`] needs.

use std::path::PathBuf;

use rustide_debug_adapter::{DebugAdapterClient, DebugAdapterLaunchOptions, PauseReason, SourceFile, fixtures::FakeDebugAdapter};
use rustide_workspace::{
    BreakpointAction, BreakpointExpression, BreakpointId, BreakpointMessage, BreakpointPart, BreakpointSettings, DebugSession, DebugSessionEvent,
    DebugSessionState, DebugStepKind, ExpressionKind, HitComparison, HitCondition, LineBreakpoint, PausedFrames, RunDestination,
};
use tempfile::TempDir;

use crate::{
    debug_session::DrivenSession,
    real_debugger::{build_program_of, launch_of},
};

/// The program that these tests debug. It comes to [`LOOP_LINE`] six times and calls `Twice` from there.
const PROGRAM: &str = "namespace Shop.App;

internal static class Program
{
    private static int Twice(int price)
    {
        int doubled = price * 2;
        return doubled;
    }

    private static int Endless { get { while (true) { } } }

    private static int Main()
    {
        int total = 0;
        for (int round = 1; round <= 6; round++)
        {
            total = Twice(round / 3);
        }
        System.Console.WriteLine(total);
        return 0;
    }
}
";

/// The line of [`PROGRAM`], counted from one, that the program comes to in each round.
const LOOP_LINE: u32 = 18;

/// The line of [`PROGRAM`], counted from one, inside of the method that is called from there.
const INSIDE_LINE: u32 = 7;

/// The identifier of the breakpoint on [`LOOP_LINE`].
const FIRST: BreakpointId = BreakpointId::new(1);

/// The identifier of the breakpoint on [`INSIDE_LINE`].
const SECOND: BreakpointId = BreakpointId::new(2);

/// The built program.
pub(crate) struct BuiltProgram {
    /// The folder with it.
    folder: TempDir,
    /// The source file.
    source: PathBuf,
    /// The assembly.
    assembly: PathBuf,
}

impl BuiltProgram {
    /// Builds [`PROGRAM`].
    fn new() -> Result<Self, String> {
        Self::of(PROGRAM)
    }

    /// Builds the program with the source `text`.
    pub(crate) fn of(text: &str) -> Result<Self, String> {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let (source, assembly) = build_program_of(text, folder.path())?;
        Ok(Self { folder, source, assembly })
    }

    /// Returns the source file as a session is told it.
    fn source_file(&self) -> SourceFile {
        SourceFile { name: "Program.cs".to_owned(), path: self.source.to_string_lossy().into_owned() }
    }

    /// Returns the place on `line` of the source file.
    pub(crate) fn destination(&self, line: u32) -> RunDestination {
        RunDestination { source: self.source_file(), line, is_forced: false }
    }

    /// Starts a session of the program with `breakpoints`.
    pub(crate) fn start(&self, breakpoints: Vec<LineBreakpoint>) -> DrivenSession {
        let client = DebugAdapterClient::start(DebugAdapterLaunchOptions::from_environment());
        let mut driven = DrivenSession::start(FakeDebugAdapter::default(), client, launch_of(self.folder.path(), &self.assembly, &[]));
        let set = driven.session.set_breakpoints(self.source_file(), breakpoints);
        driven.take(set);
        driven
    }
}

/// Returns the settings with the message `text`, after which the program goes on as `should_go_on` says.
fn message(text: &str, should_go_on: bool) -> BreakpointSettings {
    let action = BreakpointMessage::new(text.to_owned()).ok().map(|message| BreakpointAction { message, should_go_on });
    BreakpointSettings { action, ..BreakpointSettings::default() }
}

/// Returns the expression `text`, whose value has to be as `kind` says.
fn expression(kind: ExpressionKind, text: &str) -> Option<BreakpointExpression> {
    BreakpointExpression::new(kind, text.to_owned()).ok()
}

/// Returns the messages that breakpoints have written in `driven`, in order.
fn messages(driven: &DrivenSession) -> Vec<&str> {
    driven.events.iter().filter_map(|event| if let DebugSessionEvent::BreakpointMessage { text } = event { Some(text.as_str()) } else { None }).collect()
}

/// Lets the program of `driven` run on after each pause until it has ended, and returns whether it did.
pub(crate) fn run_to_the_end(driven: &mut DrivenSession) -> bool {
    let has_ended = |session: &DebugSession| matches!(session.state(), DebugSessionState::Ended(_));
    let is_paused = |session: &DebugSession| matches!(session.state(), DebugSessionState::Paused { .. });
    while driven.drive_until(|session| has_ended(session) || (is_paused(session) && !session.is_resuming())) {
        if has_ended(&driven.session) {
            return driven.wait_until_debugger_is_gone();
        }
        let Ok(step) = driven.session.resume() else { return false };
        driven.take(step);
    }
    false
}

/// Covers BREAKPOINT-032, BREAKPOINT-081 and BREAKPOINT-085 with the debugger that Rustide ships: each kind of condition, and disabling once hit, pauses the
/// program in the rounds that it is about and in no other.
#[test]
fn real_debugger_when_a_breakpoint_has_conditions_should_pause_in_the_rounds_that_they_hold_in() {
    // Arrange
    let program = BuiltProgram::new().expect("the program is built");
    let counted = |comparison, count| BreakpointSettings { hit_condition: HitCondition::new(comparison, count).ok(), ..BreakpointSettings::default() };
    let with = |kind, text: &str| BreakpointSettings { expression: expression(kind, text), ..BreakpointSettings::default() };
    let cases: [(BreakpointSettings, &[&str]); 7] = [
        (with(ExpressionKind::IsTrue, "round == 3"), &["round 3"]),
        (with(ExpressionKind::HasChanged, "round / 3"), &["round 1", "round 3", "round 6"]),
        (counted(HitComparison::Equal, 2), &["round 2"]),
        (counted(HitComparison::MultipleOf, 2), &["round 2", "round 4", "round 6"]),
        (counted(HitComparison::AtLeast, 5), &["round 5", "round 6"]),
        (BreakpointSettings { is_disabled_once_hit: true, ..BreakpointSettings::default() }, &["round 1"]),
        (BreakpointSettings { hit_condition: HitCondition::new(HitComparison::Equal, 2).ok(), ..with(ExpressionKind::IsTrue, "round > 3") }, &["round 5"]),
    ];

    for (conditions, expected) in cases {
        let settings = BreakpointSettings { action: message("round {round}", false).action, ..conditions };
        let mut driven = program.start(vec![LineBreakpoint { id: FIRST, line: LOOP_LINE, settings: settings.clone() }]);

        // Act
        let has_ended = run_to_the_end(&mut driven);

        // Assert
        assert!(has_ended, "settings: {settings:?}, events: {:?}", driven.events);
        assert_eq!(messages(&driven), expected, "settings: {settings:?}, events: {:?}", driven.events);
        assert_eq!(usize::try_from(driven.session.pause_count()), Ok(expected.len()), "settings: {settings:?}");
    }
}

/// Covers BREAKPOINT-034, BREAKPOINT-084 and BREAKPOINT-086 with the debugger that Rustide ships: a breakpoint does nothing until the one that it waits for has
/// taken effect, and messages have their values while the program never pauses.
#[test]
fn real_debugger_when_a_breakpoint_waits_for_another_should_begin_with_that_one() {
    // Arrange
    let program = BuiltProgram::new().expect("the program is built");
    let awaited = BreakpointSettings { expression: expression(ExpressionKind::IsTrue, "round == 4"), ..message("round {round}", true) };
    let waiting = BreakpointSettings { waits_for: Some(FIRST), ..message("price {price}", true) };
    let mut driven = program
        .start(vec![LineBreakpoint { id: SECOND, line: INSIDE_LINE, settings: waiting }, LineBreakpoint { id: FIRST, line: LOOP_LINE, settings: awaited }]);

    // Act
    let has_ended = run_to_the_end(&mut driven);

    // Assert
    assert!(has_ended, "events: {:?}", driven.events);
    assert_eq!(messages(&driven), ["round 4", "price 1", "price 1", "price 2"], "events: {:?}", driven.events);
    assert_eq!(driven.session.pause_count(), 0);
}

/// Covers BREAKPOINT-035 and BREAKPOINT-083 with the debugger that Rustide ships: an expression that makes no sense, evaluated by the debugger or by the
/// session, and one that never ends pause the program and tell why, and the program can go on.
#[test]
fn real_debugger_when_an_expression_cannot_be_evaluated_should_pause_and_say_why() {
    // Arrange
    let program = BuiltProgram::new().expect("the program is built");
    let with = |kind, text: &str| BreakpointSettings { expression: expression(kind, text), ..BreakpointSettings::default() };
    let cases = [
        (with(ExpressionKind::IsTrue, "missing == 1"), BreakpointPart::Condition, "missing"),
        (with(ExpressionKind::HasChanged, "missing"), BreakpointPart::Condition, "missing"),
        (with(ExpressionKind::HasChanged, "Endless"), BreakpointPart::Condition, ""),
        (message("{missing}", true), BreakpointPart::Message, "missing"),
        (with(ExpressionKind::IsTrue, "round == 😀"), BreakpointPart::Condition, "Not sent to the debugger"),
        (message("{round + 😀}", true), BreakpointPart::Message, "Not sent to the debugger"),
    ];

    for (settings, part, expected) in cases {
        let mut driven = program.start(vec![LineBreakpoint { id: FIRST, line: LOOP_LINE, settings: settings.clone() }]);

        // Act
        let has_paused = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Paused { .. } | DebugSessionState::Ended(_)));
        let state = driven.session.state().clone();
        let resumed = driven.session.resume().map(|step| driven.take(step));
        let has_run_on = driven.drive_until(|session| session.state() == &DebugSessionState::Running);
        let stopped = driven.session.stop();
        driven.take(stopped);

        // Assert
        assert_eq!((has_paused, resumed, has_run_on), (true, Ok(()), true), "settings: {settings:?}, events: {:?}", driven.events);
        assert!(matches!(state, DebugSessionState::Paused { reason: PauseReason::Breakpoint, .. }), "settings: {settings:?}, state: {state:?}");
        let is_told = |event: &DebugSessionEvent| matches!(event, DebugSessionEvent::BreakpointFailed { part: failed, reason } if *failed == part && !reason.is_empty() && reason.contains(expected));
        assert!(driven.events.iter().any(is_told), "settings: {settings:?}, events: {:?}", driven.events);
        assert!(driven.wait_until_debugger_is_gone(), "the test does not end before the debugger's process is gone (DEBUGRUN-029)");
    }
}

/// Covers BREAKPOINT-083 with the debugger that Rustide ships: why a condition that the debugger evaluates itself could not be evaluated is told once, although
/// the debugger writes it on the error stream, too.
#[test]
fn real_debugger_when_a_condition_cannot_be_evaluated_should_tell_it_once() {
    // Arrange
    let program = BuiltProgram::new().expect("the program is built");
    let settings = BreakpointSettings { expression: expression(ExpressionKind::IsTrue, "missing == 1"), ..BreakpointSettings::default() };
    let mut driven = program.start(vec![LineBreakpoint { id: FIRST, line: LOOP_LINE, settings }]);

    // Act
    let has_paused = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Paused { .. } | DebugSessionState::Ended(_)));
    let stopped = driven.session.stop();
    driven.take(stopped);
    let is_gone = driven.wait_until_debugger_is_gone();

    // Assert
    assert_eq!((has_paused, is_gone), (true, true), "events: {:?}", driven.events);
    let failures = driven.events.iter().filter(|event| matches!(event, DebugSessionEvent::BreakpointFailed { .. })).count();
    let echoes: Vec<_> = driven.events.iter().filter(|event| matches!(event, DebugSessionEvent::Output { text, .. } if text.contains("missing"))).collect();
    assert_eq!((failures, echoes), (1, Vec::new()), "events: {:?}", driven.events);
}

/// Covers BREAKPOINT-082 with the debugger that Rustide ships: a step over a call in which a breakpoint only writes a message ends behind the call.
#[test]
fn real_debugger_when_a_step_passes_a_breakpoint_that_goes_on_should_end_where_the_step_ends() {
    // Arrange
    let program = BuiltProgram::new().expect("the program is built");
    let first = LineBreakpoint { id: FIRST, line: LOOP_LINE, settings: BreakpointSettings::default() };
    let mut driven = program.start(vec![first, LineBreakpoint { id: SECOND, line: INSIDE_LINE, settings: message("price {price}", true) }]);
    let has_listed_pause = |session: &DebugSession, pause_count: u64| {
        matches!(session.state(), DebugSessionState::Ended(_)) || (session.pause_count() == pause_count && session.frames() != &PausedFrames::Unknown)
    };
    let has_paused = driven.drive_until(|session| has_listed_pause(session, 1));

    // Act
    let was_taken = driven.session.step(DebugStepKind::Over).map(|step| driven.take(step));
    let has_stepped = driven.drive_until(|session| has_listed_pause(session, 2));

    // Assert
    assert_eq!((has_paused, was_taken, has_stepped), (true, Ok(()), true), "events: {:?}", driven.events);
    assert!(matches!(driven.session.state(), DebugSessionState::Paused { reason: PauseReason::Step, .. }), "state: {:?}", driven.session.state());
    let line = if let PausedFrames::Listed { frames, .. } = driven.session.frames() { frames.first().map(|frame| frame.line) } else { None };
    assert_eq!((line, messages(&driven)), (Some(LOOP_LINE + 1), vec!["price 0"]), "events: {:?}", driven.events);
    let stopped = driven.session.stop();
    driven.take(stopped);
    assert!(driven.wait_until_debugger_is_gone(), "the test does not end before the debugger's process is gone (DEBUGRUN-029)");
}
