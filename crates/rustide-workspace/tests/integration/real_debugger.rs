//! End-to-end tests with the real debugger and the .NET SDK: a small program of our own is built and debugged. They need no network. Run
//! `build/install-tools.ps1` first, which installs both, and dot-source `build/environment.ps1`.

use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use rustide_debug_adapter::{
    DebugAdapterClient, DebugAdapterLaunchOptions, ExceptionBreakMode, LaunchRequest, OutputCategory, PauseReason, SourceFile, fixtures::FakeDebugAdapter,
};
use rustide_platform::ProcessTree;
use rustide_workspace::{
    BreakpointBinding, DebugSession, DebugSessionEnd, DebugSessionEvent, DebugSessionState, DebugStepKind, PausedFrames, SessionBreakpoint,
    fixtures::plain_breakpoints,
};

use crate::debug_session::DrivenSession;

/// The program that these tests debug. The breakpoint of the tests is on [`CALL_LINE`]; with an argument the program throws on [`THROW_LINE`].
const PROGRAM: &str = "namespace Shop.App;

internal static class Program
{
    private static int Twice(int price)
    {
        int doubled = price * 2;
        return doubled;
    }

    private static int Main(string[] arguments)
    {
        if (arguments.Length > 0)
        {
            throw new System.InvalidOperationException(\"the cart is empty\");
        }
        int price = 21;
        int total = Twice(price);
        System.Console.WriteLine(\"total \" + total);
        while (total > 41)
        {
            total--;
        }
        try
        {
            throw new System.FormatException(\"the price is no number\");
        }
        catch (System.FormatException)
        {
            total = 0;
        }
        return 3;
    }
}
";

/// The line of [`PROGRAM`], counted from one, on which `Main` calls `Twice`.
const CALL_LINE: u32 = 18;

/// The line of [`PROGRAM`], counted from one, on which `Main` throws an exception when the program has an argument.
const THROW_LINE: u32 = 15;

/// Returns the .NET SDK's program: the one `RUSTIDE_DOTNET` names, or else `dotnet` on the search path.
fn dotnet() -> PathBuf {
    env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from)
}

/// Writes [`PROGRAM`] as a console project into `folder` and builds it, as [`build_program_of`] does.
///
/// # Errors
///
/// Returns what went wrong, with what the build wrote.
fn build_program(folder: &Path) -> Result<(PathBuf, PathBuf), String> {
    build_program_of(PROGRAM, folder)
}

/// Writes `program` as a console project into `folder` and builds it. Returns the source file and the built assembly.
///
/// # Errors
///
/// Returns what went wrong, with what the build wrote.
pub(crate) fn build_program_of(program: &str, folder: &Path) -> Result<(PathBuf, PathBuf), String> {
    let source = folder.join("Program.cs");
    let project =
        "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><OutputType>Exe</OutputType><TargetFramework>net11.0</TargetFramework></PropertyGroup></Project>";
    let written = fs::write(&source, program)
        .and_then(|()| fs::write(folder.join("Shop.App.csproj"), project))
        .and_then(|()| fs::write(folder.join("nuget.config"), "<configuration><packageSources><clear /></packageSources></configuration>"));
    written.map_err(|error| format!("the project could not be written: {error}"))?;
    let build = Command::new(dotnet())
        .args(["build", "--nologo", "--disable-build-servers", "-nodeReuse:false", "-c", "Debug"])
        .current_dir(folder)
        .output()
        .map_err(|error| format!("the .NET SDK could not be started: {error}"))?;
    let assembly = folder.join("bin/Debug/net11.0/Shop.App.dll");
    if build.status.success() && assembly.exists() {
        Ok((source, assembly))
    } else {
        Err(format!("the program was not built: {}{}", String::from_utf8_lossy(&build.stdout), String::from_utf8_lossy(&build.stderr)))
    }
}

/// Returns the request that launches the built `assembly` in `folder` with `arguments` and lets it run.
pub(crate) fn launch_of(folder: &Path, assembly: &Path, arguments: &[&str]) -> LaunchRequest {
    let mut all_arguments = vec![assembly.to_string_lossy().into_owned()];
    all_arguments.extend(arguments.iter().map(|argument| (*argument).to_owned()));
    LaunchRequest {
        program: dotnet().to_string_lossy().into_owned(),
        arguments: all_arguments,
        working_directory: folder.to_string_lossy().into_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry: false,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    }
}

/// Returns the name and the line of the newest frame that `session` knows, when the debugger has listed the frames of the pause.
fn newest_frame(session: &DebugSession) -> Option<(String, u32, Option<String>)> {
    match session.frames() {
        PausedFrames::Listed { frames, .. } => {
            frames.first().map(|frame| (frame.name.clone(), frame.line, frame.source.as_ref().map(|source| source.name.clone())))
        }
        PausedFrames::Unknown | PausedFrames::Refused { .. } => None,
    }
}

/// Covers DEBUGRUN-001, DEBUGRUN-006, DEBUGRUN-020, DEBUGRUN-023, DEBUGRUN-030, DEBUGRUN-050, BREAKPOINT-004 and BREAKPOINT-013 with the debugger that
/// Rustide ships: a program is started under it, pauses at a breakpoint that was set before it ran, steps into a method, runs on, writes a line and ends
/// with its exit code. Every message of the debugger on the way is one that the client reads. Nothing is left of the debugger afterwards (DEBUGRUN-029).
#[test]
fn debug_session_when_a_real_program_runs_to_a_breakpoint_steps_and_ends_should_follow_the_debugger() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder for the program can be made");
    let (source_path, assembly) = build_program(folder.path()).expect("the program is built");
    let path = source_path.to_string_lossy().into_owned();
    let launch = launch_of(folder.path(), &assembly, &[]);
    let client = DebugAdapterClient::start(DebugAdapterLaunchOptions::from_environment());
    let mut driven = DrivenSession::start(FakeDebugAdapter::default(), client, launch);
    let has_listed_pause = |session: &DebugSession, pause_count: u64| {
        matches!(session.state(), DebugSessionState::Ended(_)) || (session.pause_count() == pause_count && newest_frame(session).is_some())
    };

    // Act
    let set = driven.session.set_breakpoints(SourceFile { name: "Program.cs".to_owned(), path: path.clone() }, plain_breakpoints([CALL_LINE]));
    driven.take(set);
    let has_paused = driven.drive_until(|session| has_listed_pause(session, 1));
    let at_the_breakpoint = (driven.session.state().clone(), newest_frame(&driven.session), driven.session.breakpoints_of(&path).to_vec());
    let stepped = driven.session.step(DebugStepKind::Into).map(|step| driven.take(step));
    let has_stepped = driven.drive_until(|session| has_listed_pause(session, 2));
    let after_the_step = (driven.session.state().clone(), newest_frame(&driven.session));
    let resumed = driven.session.resume().map(|step| driven.take(step));
    let has_ended = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)));
    let is_debugger_gone = driven.wait_until_debugger_is_gone();

    // Assert
    assert_eq!((has_paused, has_stepped, has_ended), (true, true, true), "state: {:?}, events: {:?}", driven.session.state(), driven.events);
    assert_eq!((stepped, resumed), (Ok(()), Ok(())));
    let (state, frame, breakpoints) = at_the_breakpoint;
    assert!(matches!(state, DebugSessionState::Paused { reason: PauseReason::Breakpoint, thread_id: Some(_), .. }), "state: {state:?}");
    assert!(matches!(&frame, Some((name, CALL_LINE, Some(file))) if name.contains("Main") && file == "Program.cs"), "frame: {frame:?}");
    assert_eq!(breakpoints, [SessionBreakpoint { line: CALL_LINE, binding: BreakpointBinding::Bound { line: CALL_LINE } }]);
    let (stepped_state, stepped_frame) = after_the_step;
    assert!(matches!(stepped_state, DebugSessionState::Paused { reason: PauseReason::Step, .. }), "state: {stepped_state:?}");
    assert!(matches!(&stepped_frame, Some((name, line, _)) if name.contains("Twice") && *line < CALL_LINE), "frame: {stepped_frame:?}");
    assert_eq!(driven.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: Some(3) }));
    let has_written = driven
        .events
        .iter()
        .any(|event| matches!(event, DebugSessionEvent::Output { category: OutputCategory::StandardOutput, text } if text.contains("total 42")));
    assert!(has_written, "events: {:?}", driven.events);
    assert!(driven.session.process_id().is_some(), "the debugger tells the program's process");
    assert!(is_debugger_gone, "the test does not end before the debugger's process is gone (DEBUGRUN-029)");
}

/// Covers DEBUGRUN-060 and DEBUGRUN-072 with the debugger that Rustide ships: an exception that nothing handles pauses the program at the statement that
/// threw it, without the debugger having been told anything about exceptions, and the debugger tells its type and its message. Stop Debugging ends it,
/// and nothing is left of the debugger afterwards (DEBUGRUN-029). Covers MEMPROF-011 too: the debugged program is the user's, not one that Rustide has started.
#[test]
fn debug_session_when_a_real_program_throws_an_exception_that_nothing_handles_should_pause_there_and_know_the_exception() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder for the program can be made");
    let (_, assembly) = build_program(folder.path()).expect("the program is built");
    let client = DebugAdapterClient::start(DebugAdapterLaunchOptions::from_environment());
    let mut driven = DrivenSession::start(FakeDebugAdapter::default(), client, launch_of(folder.path(), &assembly, &["empty"]));

    // Act
    let has_paused = driven
        .drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)) || (session.exception().is_some() && newest_frame(session).is_some()));
    let state = driven.session.state().clone();
    let exception = driven.session.exception().cloned();
    let frame = newest_frame(&driven.session);
    let is_of_rustide = driven.session.process_id().map(ProcessTree::has_started);
    let stopped = driven.session.stop();
    driven.take(stopped);
    let is_debugger_gone = driven.wait_until_debugger_is_gone();

    // Assert
    assert!(has_paused, "state: {:?}, events: {:?}", driven.session.state(), driven.events);
    assert!(matches!(state, DebugSessionState::Paused { reason: PauseReason::Exception, thread_id: Some(_), .. }), "state: {state:?}");
    let told = exception.map(|thrown| (thrown.details.full_type_name, thrown.details.message, thrown.break_mode));
    assert_eq!(told, Some(("System.InvalidOperationException".to_owned(), Some("the cart is empty".to_owned()), ExceptionBreakMode::Unhandled)));
    assert!(matches!(&frame, Some((name, THROW_LINE, Some(file))) if name.contains("Main") && file == "Program.cs"), "frame: {frame:?}");
    assert_eq!(is_of_rustide, Some(false));
    assert_eq!(driven.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Stopped));
    assert_eq!(driven.session.exception(), None);
    assert!(is_debugger_gone, "the test does not end before the debugger's process is gone (DEBUGRUN-029)");
}

/// Covers DEBUGRUN-031 and DEBUGRUN-032 with the debugger that Rustide ships: steps stop at the opening and at the closing brace of a method and of a loop, and
/// a step into a line that only calls the framework ends at the next line of the program, never in code of the framework.
#[test]
fn step_when_a_real_program_is_stepped_through_should_stop_at_braces_and_only_in_the_code_of_the_user() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder for the program can be made");
    let (source_path, assembly) = build_program(folder.path()).expect("the program is built");
    let path = source_path.to_string_lossy().into_owned();
    let client = DebugAdapterClient::start(DebugAdapterLaunchOptions::from_environment());
    let mut driven = DrivenSession::start(FakeDebugAdapter::default(), client, launch_of(folder.path(), &assembly, &[]));
    let set = driven.session.set_breakpoints(SourceFile { name: "Program.cs".to_owned(), path }, plain_breakpoints([CALL_LINE]));
    driven.take(set);
    let has_listed_pause = |session: &DebugSession, pause_count: u64| {
        matches!(session.state(), DebugSessionState::Ended(_)) || (session.pause_count() == pause_count && newest_frame(session).is_some())
    };
    let has_paused = driven.drive_until(|session| has_listed_pause(session, 1));
    // From the call into `Twice`, through it and back to the call, over the call of the framework, and through the loop.
    let steps = [
        (DebugStepKind::Into, 6),
        (DebugStepKind::Over, 7),
        (DebugStepKind::Over, 8),
        (DebugStepKind::Over, 9),
        (DebugStepKind::Over, CALL_LINE),
        (DebugStepKind::Over, 19),
        (DebugStepKind::Into, 20),
        (DebugStepKind::Into, 21),
        (DebugStepKind::Into, 22),
        (DebugStepKind::Into, 23),
    ];

    // Act
    let mut stopped_at = Vec::new();
    for (pause_count, (kind, _)) in (2..).zip(steps) {
        if let Ok(step) = driven.session.step(kind) {
            driven.take(step);
            driven.drive_until(|session| has_listed_pause(session, pause_count));
        }
        stopped_at.push(newest_frame(&driven.session).map(|(_, line, file)| (line, file)));
    }
    let stopped = driven.session.stop();
    driven.take(stopped);
    let is_debugger_gone = driven.wait_until_debugger_is_gone();

    // Assert
    assert!(has_paused, "events: {:?}", driven.events);
    let expected: Vec<_> = steps.into_iter().map(|(_, line)| Some((line, Some("Program.cs".to_owned())))).collect();
    assert_eq!(stopped_at, expected);
    assert!(is_debugger_gone, "the test does not end before the debugger's process is gone (DEBUGRUN-029)");
}

/// Covers DEBUGRUN-063 with the debugger that Rustide ships: an exception that the program handles does not pause it.
#[test]
fn debug_session_when_a_real_program_handles_an_exception_should_not_pause() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder for the program can be made");
    let (_, assembly) = build_program(folder.path()).expect("the program is built");
    let client = DebugAdapterClient::start(DebugAdapterLaunchOptions::from_environment());
    let mut driven = DrivenSession::start(FakeDebugAdapter::default(), client, launch_of(folder.path(), &assembly, &[]));

    // Act
    driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_) | DebugSessionState::Paused { .. }));

    // Assert
    let state = driven.session.state();
    assert_eq!(state, &DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: Some(3) }), "events: {:?}", driven.events);
    assert_eq!(driven.session.pause_count(), 0);
    assert!(driven.wait_until_debugger_is_gone(), "the test does not end before the debugger's process is gone (DEBUGRUN-029)");
}

/// Covers DEBUGRUN-063 with the debugger that Rustide ships: Continue after an exception that nothing handles ends the program.
#[test]
fn resume_when_a_real_program_is_paused_at_an_unhandled_exception_should_end_the_program() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder for the program can be made");
    let (_, assembly) = build_program(folder.path()).expect("the program is built");
    let client = DebugAdapterClient::start(DebugAdapterLaunchOptions::from_environment());
    let mut driven = DrivenSession::start(FakeDebugAdapter::default(), client, launch_of(folder.path(), &assembly, &["empty"]));
    let has_paused = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)) || session.exception().is_some());

    // Act
    let resumed = driven.session.resume().map(|step| driven.take(step));
    let has_ended = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)) || session.pause_count() > 1);

    // Assert
    assert_eq!((has_paused, resumed, has_ended), (true, Ok(()), true), "events: {:?}", driven.events);
    let state = driven.session.state();
    assert!(matches!(state, DebugSessionState::Ended(DebugSessionEnd::Exited { .. })), "state: {state:?}");
    assert!(driven.wait_until_debugger_is_gone(), "the test does not end before the debugger's process is gone (DEBUGRUN-029)");
}

/// Covers DEBUGRUN-063 with the debugger that Rustide ships: a program that an unhandled exception ended after Continue has no exit code, though this debugger
/// tells a 0 for it, and the session goes on knowing the exception.
#[test]
fn resume_when_an_unhandled_exception_ends_a_real_program_should_tell_the_exception_and_no_exit_code() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder for the program can be made");
    let (_, assembly) = build_program(folder.path()).expect("the program is built");
    let client = DebugAdapterClient::start(DebugAdapterLaunchOptions::from_environment());
    let mut driven = DrivenSession::start(FakeDebugAdapter::default(), client, launch_of(folder.path(), &assembly, &["empty"]));
    let has_paused = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)) || session.exception().is_some());

    // Act
    let resumed = driven.session.resume().map(|step| driven.take(step));
    let has_ended = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)));

    // Assert
    assert_eq!((has_paused, resumed, has_ended), (true, Ok(()), true), "events: {:?}", driven.events);
    assert_eq!(driven.session.state(), &DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: None }), "events: {:?}", driven.events);
    let type_name = driven.session.unhandled_exception().and_then(|exception| exception.type_name.as_deref());
    assert_eq!(type_name, Some("System.InvalidOperationException"));
    assert!(driven.wait_until_debugger_is_gone(), "the test does not end before the debugger's process is gone (DEBUGRUN-029)");
}

/// Covers DEBUGRUN-033, BREAKPOINT-004 and BREAKPOINT-019 with the debugger that Rustide ships: a breakpoint that is set while the program is paused is
/// bound, a step over a call pauses at it inside the call, and after it is gone the program runs past its line.
#[test]
fn step_when_a_breakpoint_is_inside_the_call_that_is_stepped_over_should_pause_at_the_breakpoint() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder for the program can be made");
    let (source_path, assembly) = build_program(folder.path()).expect("the program is built");
    let path = source_path.to_string_lossy().into_owned();
    let source = || SourceFile { name: "Program.cs".to_owned(), path: path.clone() };
    let client = DebugAdapterClient::start(DebugAdapterLaunchOptions::from_environment());
    let mut driven = DrivenSession::start(FakeDebugAdapter::default(), client, launch_of(folder.path(), &assembly, &[]));
    let set = driven.session.set_breakpoints(source(), plain_breakpoints([CALL_LINE]));
    driven.take(set);
    let has_listed_pause = |session: &DebugSession, pause_count: u64| {
        matches!(session.state(), DebugSessionState::Ended(_)) || (session.pause_count() == pause_count && newest_frame(session).is_some())
    };
    let has_paused = driven.drive_until(|session| has_listed_pause(session, 1));
    let inside = 7;

    // Act
    let added = driven.session.set_breakpoints(source(), plain_breakpoints([inside, CALL_LINE]));
    driven.take(added);
    let is_bound = driven.drive_until(|session| {
        let inside_binding = session.breakpoints_of(&path).iter().find(|breakpoint| breakpoint.line == inside).map(|breakpoint| breakpoint.binding.clone());
        inside_binding == Some(BreakpointBinding::Bound { line: inside })
    });
    let stepped = driven.session.step(DebugStepKind::Over).map(|step| driven.take(step));
    let has_stepped = driven.drive_until(|session| has_listed_pause(session, 2));
    let at_the_breakpoint = (driven.session.state().clone(), newest_frame(&driven.session).map(|(_, line, _)| line));
    let removed = driven.session.set_breakpoints(source(), Vec::new());
    driven.take(removed);
    let resumed = driven.session.resume().map(|step| driven.take(step));
    let has_ended = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Ended(_)));

    // Assert
    assert_eq!((has_paused, is_bound, has_stepped, has_ended), (true, true, true, true), "events: {:?}", driven.events);
    assert_eq!((stepped, resumed), (Ok(()), Ok(())));
    let (state, line) = at_the_breakpoint;
    assert!(matches!(state, DebugSessionState::Paused { reason: PauseReason::Breakpoint, .. }), "state: {state:?}");
    assert_eq!(line, Some(inside));
    assert_eq!(driven.session.pause_count(), 2, "nothing pauses at a breakpoint that is gone");
    assert!(driven.wait_until_debugger_is_gone(), "the test does not end before the debugger's process is gone (DEBUGRUN-029)");
}
