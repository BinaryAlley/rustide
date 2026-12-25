//! End-to-end tests of a program that runs to a place in the source, with the real debugger and the .NET SDK (DEBUGRUN-120, DEBUGRUN-121). They need what
//! [`crate::real_debugger`] needs.

use rustide_debug_adapter::{ExceptionBreaks, ExceptionSelection, PauseReason};
use rustide_workspace::{
    BreakpointExpression, BreakpointId, BreakpointSettings, DebugSession, DebugSessionState, ExpressionKind, LineBreakpoint, PausedFrames, RunDestination,
};

use crate::{
    debug_session::DrivenSession,
    real_debugger_breakpoints::{BuiltProgram, run_to_the_end},
};

/// The program that these tests debug. It calls `Twice` three times, and then throws an exception that it handles itself.
const PROGRAM: &str = "namespace Shop.App;

internal static class Program
{
    private static int Twice(int price)
    {
        int doubled = price * 2;
        return doubled;
    }

    private static int Main()
    {
        int total = 0;
        for (int round = 1; round <= 3; round++)
        {
            total += Twice(round);
        }
        try
        {
            throw new System.InvalidOperationException(\"handled\");
        }
        catch (System.InvalidOperationException)
        {
            total++;
        }
        System.Console.WriteLine(total);
        return 0;
    }
}
";

/// The line inside of the method that is called three times.
const INSIDE_LINE: u32 = 7;

/// The line that the program comes to three times.
const LOOP_LINE: u32 = 16;

/// The line that throws the exception which the program handles.
const THROWING_LINE: u32 = 20;

/// The line that the program comes to last.
const LAST_LINE: u32 = 26;

/// Returns a breakpoint on `line` with `settings`.
fn breakpoint(line: u32, settings: BreakpointSettings) -> LineBreakpoint {
    LineBreakpoint { id: BreakpointId::new(1), line, settings }
}

/// Waits until the program of `driven` is paused and the debugger has listed its frames, and returns why and on which line; `None` when it has ended.
fn next_pause(driven: &mut DrivenSession) -> Option<(PauseReason, Option<u32>)> {
    let is_there = |session: &DebugSession| match session.state() {
        DebugSessionState::Ended(_) => true,
        DebugSessionState::Paused { .. } => !session.is_resuming() && session.frames() != &PausedFrames::Unknown,
        DebugSessionState::Starting | DebugSessionState::Running => false,
    };
    driven.drive_until(is_there);
    let line = if let PausedFrames::Listed { frames, .. } = driven.session.frames() { frames.first().map(|frame| frame.line) } else { None };
    if let DebugSessionState::Paused { reason, .. } = driven.session.state() { Some((*reason, line)) } else { None }
}

/// Covers DEBUGRUN-120 with the debugger that Rustide ships: a program that is started to a place pauses there before it has come further, runs from there to
/// another place, and to its end after that, although it comes to the first place again.
#[test]
fn real_debugger_when_the_program_runs_to_places_should_pause_at_each_once() {
    // Arrange
    let program = BuiltProgram::of(PROGRAM).expect("the program is built");
    let mut driven = program.start(Vec::new());

    // Act
    let set = driven.session.set_destination(program.destination(LOOP_LINE));
    driven.take(set);
    let first = next_pause(&mut driven);
    let asked = driven.session.run_to(program.destination(LAST_LINE)).map(|step| driven.take(step));
    let second = next_pause(&mut driven);
    let has_ended = run_to_the_end(&mut driven);

    // Assert
    assert_eq!((first, asked), (Some((PauseReason::Step, Some(LOOP_LINE))), Ok(())), "events: {:?}", driven.events);
    assert_eq!(second, Some((PauseReason::Step, Some(LAST_LINE))), "events: {:?}", driven.events);
    assert_eq!((has_ended, driven.session.pause_count()), (true, 2), "events: {:?}", driven.events);
}

/// Covers DEBUGRUN-120 with the debugger that Rustide ships: a breakpoint on the way pauses the program, which does not pause at the place after that.
#[test]
fn real_debugger_when_a_breakpoint_is_on_the_way_should_pause_there_and_forget_the_place() {
    // Arrange
    let program = BuiltProgram::of(PROGRAM).expect("the program is built");
    let mut driven = program.start(vec![breakpoint(INSIDE_LINE, BreakpointSettings::default())]);

    // Act
    let set = driven.session.set_destination(program.destination(LAST_LINE));
    driven.take(set);
    let first = next_pause(&mut driven);
    let has_ended = run_to_the_end(&mut driven);

    // Assert
    assert_eq!(first, Some((PauseReason::Breakpoint, Some(INSIDE_LINE))), "events: {:?}", driven.events);
    assert_eq!((has_ended, driven.session.pause_count()), (true, 3), "events: {:?}", driven.events);
}

/// Starts `program` with a breakpoint on [`INSIDE_LINE`] and every exception chosen, and lets it run to `line` whatever is on the way.
fn start_forced(program: &BuiltProgram, line: u32) -> DrivenSession {
    let mut driven = program.start(vec![breakpoint(INSIDE_LINE, BreakpointSettings::default())]);
    let chosen = driven.session.set_exception_breaks(ExceptionBreaks { thrown: ExceptionSelection::All, ..ExceptionBreaks::default() });
    driven.take(chosen);
    let set = driven.session.set_destination(RunDestination { is_forced: true, ..program.destination(line) });
    driven.take(set);
    driven
}

/// Covers DEBUGRUN-121 with the debugger that Rustide ships: neither the breakpoint that the program passes three times nor the exception that it handles
/// pauses it on the way.
#[test]
fn real_debugger_when_the_place_is_forced_should_pause_at_nothing_on_the_way() {
    // Arrange
    let program = BuiltProgram::of(PROGRAM).expect("the program is built");

    // Act
    let mut driven = start_forced(&program, LAST_LINE);
    let first = next_pause(&mut driven);
    let hit_count = driven.session.hit_count(BreakpointId::new(1));
    let has_ended = run_to_the_end(&mut driven);

    // Assert
    assert_eq!((first, hit_count), (Some((PauseReason::Step, Some(LAST_LINE))), 0), "events: {:?}", driven.events);
    assert_eq!((has_ended, driven.session.pause_count()), (true, 1), "events: {:?}", driven.events);
}

/// Covers DEBUGRUN-121 with the debugger that Rustide ships: once the program has paused at the place, the breakpoint and the exceptions pause it as before.
#[test]
fn real_debugger_when_a_forced_place_was_reached_should_pause_at_breakpoints_and_exceptions_again() {
    // Arrange
    let program = BuiltProgram::of(PROGRAM).expect("the program is built");
    let mut driven = start_forced(&program, LOOP_LINE);
    let first = next_pause(&mut driven);

    // Act
    let mut pauses = Vec::new();
    for _ in 0..4 {
        let resumed = driven.session.resume().map(|step| driven.take(step));
        pauses.push((resumed, next_pause(&mut driven)));
    }
    let has_ended = run_to_the_end(&mut driven);

    // Assert
    let at_breakpoint = (Ok(()), Some((PauseReason::Breakpoint, Some(INSIDE_LINE))));
    let at_exception = (Ok(()), Some((PauseReason::Exception, Some(THROWING_LINE))));
    assert_eq!(first, Some((PauseReason::Step, Some(LOOP_LINE))), "events: {:?}", driven.events);
    assert_eq!(pauses, [at_breakpoint.clone(), at_breakpoint.clone(), at_breakpoint, at_exception], "events: {:?}", driven.events);
    assert_eq!((has_ended, driven.session.hit_count(BreakpointId::new(1))), (true, 3), "events: {:?}", driven.events);
}

/// Covers DEBUGRUN-120 with the debugger that Rustide ships: on the line of a breakpoint whose condition does not hold the program pauses for the place, and
/// only the condition counts there afterwards.
#[test]
fn real_debugger_when_a_condition_does_not_hold_at_the_place_should_pause_there_once() {
    // Arrange
    let program = BuiltProgram::of(PROGRAM).expect("the program is built");
    let expression = BreakpointExpression::new(ExpressionKind::IsTrue, "round == 3".to_owned()).ok();
    let mut driven = program.start(vec![breakpoint(LOOP_LINE, BreakpointSettings { expression, ..BreakpointSettings::default() })]);

    // Act
    let set = driven.session.set_destination(program.destination(LOOP_LINE));
    driven.take(set);
    let first = next_pause(&mut driven);
    let resumed = driven.session.resume().map(|step| driven.take(step));
    let second = next_pause(&mut driven);
    let has_ended = run_to_the_end(&mut driven);

    // Assert
    assert_eq!((first, resumed), (Some((PauseReason::Step, Some(LOOP_LINE))), Ok(())), "events: {:?}", driven.events);
    assert_eq!(second, Some((PauseReason::Breakpoint, Some(LOOP_LINE))), "events: {:?}", driven.events);
    assert_eq!((has_ended, driven.session.pause_count(), driven.session.hit_count(BreakpointId::new(1))), (true, 2, 1), "events: {:?}", driven.events);
}
