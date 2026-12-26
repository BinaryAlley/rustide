//! End-to-end test of the columns that the real debugger tells (DEBUGRUN-044, IMMEDIATE-034). It needs what [`crate::real_debugger`] needs.

use rustide_debug_adapter::{DebugAdapterClient, DebugAdapterLaunchOptions, SourceFile, fixtures::FakeDebugAdapter};
use rustide_workspace::{DebugSession, DebugSessionState, DebugStepKind, PausedFrames, fixtures::plain_breakpoints};

use crate::{
    debug_session::DrivenSession,
    real_debugger::{build_program_of, launch_of},
};

/// The line with two statements. In front of the first are characters of two and three bytes that are one UTF-16 code unit each; in front of the second is
/// also one of four bytes that is two units.
const STATEMENTS: &str = "/* \u{e9}\u{20ac} */ int price = 1; /* \u{1d11e} */ int total = price;";

/// The line of [`STATEMENTS`] in the program, counted from one.
const STATEMENTS_LINE: u32 = 5;

/// Returns the columns at which the statement of the newest frame begins and ends, when the debugger has listed the frames of the pause.
fn newest_columns(session: &DebugSession) -> Option<(u32, u32)> {
    match session.frames() {
        PausedFrames::Listed { frames, .. } => frames.first().map(|frame| (frame.column, frame.end_column)),
        PausedFrames::Unknown | PausedFrames::Refused { .. } => None,
    }
}

/// Covers DEBUGRUN-044 and IMMEDIATE-034 with the debugger that Rustide ships: the columns count UTF-16 code units from one, whatever characters are in front
/// of the statement on its line.
#[test]
fn frame_when_unusual_characters_are_in_front_of_the_statement_should_have_columns_in_utf_16_units() {
    // Arrange
    let program = format!("internal static class Program\n{{\n    private static int Main()\n    {{\n{STATEMENTS}\n        return total;\n    }}\n}}\n");
    let folder = tempfile::tempdir().expect("a folder for the program can be made");
    let (source, assembly) = build_program_of(&program, folder.path()).expect("the program is built");
    let client = DebugAdapterClient::start(DebugAdapterLaunchOptions::from_environment());
    let mut driven = DrivenSession::start(FakeDebugAdapter::default(), client, launch_of(folder.path(), &assembly, &[]));
    let file = SourceFile { name: "Program.cs".to_owned(), path: source.to_string_lossy().into_owned() };
    let set = driven.session.set_breakpoints(file, plain_breakpoints([STATEMENTS_LINE]));
    driven.take(set);
    let has_listed_pause = |session: &DebugSession, pause_count: u64| {
        matches!(session.state(), DebugSessionState::Ended(_)) || (session.pause_count() == pause_count && newest_columns(session).is_some())
    };

    // Act
    driven.drive_until(|session| has_listed_pause(session, 1));
    let first = newest_columns(&driven.session);
    let step_outcome = driven.session.step(DebugStepKind::Over).map(|step| driven.take(step));
    driven.drive_until(|session| has_listed_pause(session, 2));
    let second = newest_columns(&driven.session);
    let stopped = driven.session.stop();
    driven.take(stopped);
    let is_debugger_gone = driven.wait_until_debugger_is_gone();

    // Assert
    let columns_of = |statement: &str| {
        let start = STATEMENTS.find(statement)?;
        let units = STATEMENTS.get(..start)?.encode_utf16().count() + 1;
        Some((u32::try_from(units).ok()?, u32::try_from(units + statement.len()).ok()?))
    };
    assert_eq!(step_outcome, Ok(()), "events: {:?}", driven.events);
    assert_eq!((first, second), (columns_of("int price = 1;"), columns_of("int total = price;")), "events: {:?}", driven.events);
    assert!(is_debugger_gone, "the test does not end before the debugger's process is gone (DEBUGRUN-029)");
}
