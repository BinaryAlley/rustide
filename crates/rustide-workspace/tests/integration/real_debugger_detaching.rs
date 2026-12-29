//! End-to-end tests with the real debugger and the .NET SDK of letting go of a program, which runs on without the debugger. What they need is
//! told in `real_debugger.rs`.

use std::{fs, path::Path};

use rustide_debug_adapter::{DebugAdapterClient, DebugAdapterLaunchOptions, OutputCategory, SourceFile, fixtures::FakeDebugAdapter};
use rustide_workspace::{DebugSessionEnd, DebugSessionEvent, DebugSessionState, fixtures::plain_breakpoints};

use crate::{
    debug_session::DrivenSession,
    real_debugger::{build_program_of, launch_of},
};

/// The program that these tests let go of. It says that it is there, waits for a file, at most about two minutes, writes a line, which nobody reads any more
/// when the debugger is gone, and leaves a file of its own.
const PROGRAM: &str = "namespace Shop.App;

internal static class Program
{
    private static int Main()
    {
        System.Console.WriteLine(\"open\");
        int turn = 0;
        while (!System.IO.File.Exists(\"go.txt\") && turn < 6000)
        {
            System.Threading.Thread.Sleep(20);
            turn++;
        }
        System.Console.WriteLine(\"goes on\");
        System.IO.File.WriteAllText(\"done.txt\", turn < 6000 ? \"told\" : \"never told\");
        return 0;
    }
}
";

/// The line of [`PROGRAM`], counted from one, inside the loop that waits.
const WAITING_LINE: u32 = 11;

/// Starts the program built as `assembly` in `folder` with the debugger that Rustide ships.
fn start(folder: &Path, assembly: &Path) -> DrivenSession {
    let client = DebugAdapterClient::start(DebugAdapterLaunchOptions::from_environment());
    DrivenSession::start(FakeDebugAdapter::default(), client, launch_of(folder, assembly, &[]))
}

/// Covers DEBUGRUN-161 with the debugger that Rustide ships: a program that runs and one that is paused at a breakpoint are detached, their debugger ends, and
/// they run on without it to their own end.
#[test]
fn detach_when_a_real_program_runs_or_is_paused_should_let_it_run_on_without_the_debugger() {
    for is_paused in [false, true] {
        // Arrange
        let folder = tempfile::tempdir().expect("a folder for the program can be made");
        let (source_path, assembly) = build_program_of(PROGRAM, folder.path()).expect("the program is built");
        let mut driven = start(folder.path(), &assembly);
        if is_paused {
            let source = SourceFile { name: "Program.cs".to_owned(), path: source_path.to_string_lossy().into_owned() };
            let set = driven.session.set_breakpoints(source, plain_breakpoints([WAITING_LINE]));
            driven.take(set);
        }
        let is_there = if is_paused {
            driven.drive_until(|session| matches!(session.state(), DebugSessionState::Paused { .. }))
        } else {
            driven.drive_until_happened(
                |event| matches!(event, DebugSessionEvent::Output { category: OutputCategory::StandardOutput, text } if text.contains("open")),
            )
        };

        // Act
        let detached = driven.session.detach().map(|step| driven.take(step));
        let has_ended = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)));
        let is_debugger_gone = driven.wait_until_debugger_is_gone();
        let has_finished_before = folder.path().join("done.txt").exists();
        fs::write(folder.path().join("go.txt"), "go").expect("the program can be told to go on");
        let has_finished = driven.fake_adapter.wait_until(|| fs::read_to_string(folder.path().join("done.txt")).is_ok_and(|text| text == "told"));

        // Assert
        assert!(is_there, "is paused: {is_paused}, events: {:?}", driven.events);
        assert_eq!(detached, Ok(()), "is paused: {is_paused}");
        assert!(has_ended && is_debugger_gone, "is paused: {is_paused}, state: {:?}, events: {:?}", driven.session.state(), driven.events);
        assert_eq!(driven.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Detached), "is paused: {is_paused}");
        assert!(!has_finished_before, "is paused: {is_paused}, the program waits until it is told");
        assert!(has_finished, "is paused: {is_paused}, the program does not run on without its debugger");
    }
}
