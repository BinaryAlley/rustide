//! Behavior tests for a start under the debugger whose program is not where it should be (specs/debugger/running-and-stepping.md, DEBUGRUN-150).

use std::{fs, path::Path};

use rustide_debug_adapter::fixtures::FakeDebugAdapter;
use rustide_debug_console::fixtures::FakeConsoleWindows;
use rustide_host_protocol::{BuildOutcome, StartTarget};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    build_shell::BuildShell,
    console_shell::ConsoleShell,
    debugging_shell::{DebuggingShell, START},
    fake_starter::FakeStarter,
};

/// Returns how the console program is started that is `command` with `arguments`.
fn target(command: &str, arguments: &[&str]) -> StartTarget {
    StartTarget {
        command: command.to_owned(),
        arguments: arguments.iter().map(|&argument| argument.to_owned()).collect(),
        working_directory: "bin".to_owned(),
        is_console_program: true,
    }
}

/// Sets up the shell with the program Zeta, which `start_target` starts, in the solution's folder `folder`.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell_with(folder: TempDir, start_target: StartTarget) -> Result<ConsoleShell, String> {
    let (starter, consoles, fake_adapter) = (FakeStarter::new(), FakeConsoleWindows::default(), FakeDebugAdapter::answering());
    let (connect, open) = (fake_adapter.connector(), consoles.opener());
    let solution = "<Solution>\n  <Project Path=\"Zeta/Zeta.csproj\" />\n</Solution>\n";
    let shell = BuildShell::with_programs_in(folder, solution, &[("Zeta/Zeta.csproj", Some(start_target))], |options| {
        starter.configure(options).with_debugger_connection(connect).with_console_windows(open)
    })?;
    Ok(ConsoleShell { debugging: DebuggingShell { shell, starter, fake_adapter }, consoles })
}

/// Covers DEBUGRUN-150: when the program's file is not there after the build, or the library file that the .NET host is to run, no debugger and no console
/// window comes. The start, the status bar and the output say so with the whole path, and the next start can begin.
///
/// What is wrong without it: the debugger was started and told a number of the operating system, without the path.
#[test]
fn start_when_the_file_of_the_program_is_not_there_should_say_so_with_its_path_and_start_no_debugger() {
    for (file_name, host_arguments) in [("Zeta.exe", None), ("Zeta.dll", Some(&[][..])), ("Zeta.dll", Some(&["exec"][..]))] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("bin").join(file_name).to_string_lossy().into_owned();
        let start_target = host_arguments.map_or_else(
            || target(&path, &["--verbose"]),
            |before: &[&str]| target("dotnet", &before.iter().copied().chain([path.as_str(), "--verbose"]).collect::<Vec<_>>()),
        );
        let case = format!("{start_target:?}");
        let shell = shell_with(folder, start_target).expect("the shell can be set up");
        let debugging = &shell.debugging;

        // Act
        let outcome = debugging.shell.run(START);
        let mut build = debugging.started_build(&outcome).expect("the start builds first");
        build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");
        let is_not_started = debugging.wait_for_start("notStarted");

        // Assert
        let start = debugging.newest_start();
        assert!(is_not_started, "{case}: {start}");
        let reason = start.get("reason").and_then(Value::as_str).unwrap_or_default();
        assert!(reason.contains("Zeta was not started") && reason.contains(&path) && reason.contains("does not exist"), "{case}: {reason}");
        assert!(!reason.contains("debugger"), "{case}: the debugger is not to blame: {reason}");
        assert!(debugging.shell.status_bar().contains(&path), "{case}: {}", debugging.shell.status_bar());
        let is_written = debugging.shell.wait_until_shown(|waiting| waiting.lines().iter().any(|line| line.contains(&path)));
        assert!(is_written, "{case}: {:?}", debugging.shell.lines());
        assert_eq!((debugging.fake_adapter.start_count(), shell.consoles.asked()), (0, Vec::new()), "{case}");
        assert_eq!(debugging.session(), json!({ "state": "stopped" }), "{case}");
        assert!(debugging.shell.is_enabled(START), "{case}");
    }
}

/// Covers DEBUGRUN-150 and the edge case "The program cannot be started" of the start toolbar: Start Without Debugging says the same of a missing file, for a
/// console program and for one with windows of its own, and starts nothing. A program whose file is there is started as always.
///
/// What is wrong without it: the console host was started for the missing file, so the start was running and then ended with the host's exit code 2.
#[test]
fn start_without_debugging_when_the_file_of_the_program_is_not_there_should_say_so_with_its_path_and_start_nothing() {
    for (file_name, host, is_console_program, is_there) in [
        ("Zeta.exe", None, true, false),
        ("Zeta.exe", None, false, false),
        ("Zeta.dll", Some("dotnet"), true, false),
        ("Zeta.exe", None, true, true),
        ("Zeta.dll", Some("dotnet"), true, true),
    ] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let file = folder.path().join(file_name);
        if is_there {
            fs::write(&file, "a program").expect("the folder is writable");
        }
        let path = file.to_string_lossy().into_owned();
        let start_target = StartTarget { is_console_program, ..host.map_or_else(|| target(&path, &[]), |host_name| target(host_name, &[&path])) };
        let case = format!("{start_target:?}, there: {is_there}");
        let shell = shell_with(folder, start_target).expect("the shell can be set up");
        let debugging = &shell.debugging;

        // Act
        let outcome = debugging.shell.run("debug.start-without-debugging");
        let mut build = debugging.started_build(&outcome).expect("the start builds first");
        build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).expect("the engine reads");
        let is_told = debugging.shell.wait_until_shown(|_| debugging.is_starting() == Some(false));

        // Assert
        let start = debugging.newest_start();
        assert!(is_told, "{case}: {start}");
        assert_eq!(
            (&start["state"], debugging.starter.asked().len()),
            (&json!(if is_there { "running" } else { "notStarted" }), usize::from(is_there)),
            "{case}"
        );
        if !is_there {
            let expected = format!("Zeta was not started, because its program does not exist: {path}.");
            assert_eq!((&start["reason"], debugging.shell.status_bar()), (&json!(expected), expected), "{case}");
            assert_eq!((start.get("processId"), start.get("exitCode")), (None, None), "{case}");
        }
    }
}

/// Covers DEBUGRUN-150: a program whose file is there is debugged as always, and so is one that only the system can find.
#[test]
fn start_when_the_file_of_the_program_is_there_or_unknown_should_start_the_debugger() {
    let is_there = |path: &Path| fs::write(path, "a program").map(|()| path.to_string_lossy().into_owned());
    for (command, file_name) in [(None, "Zeta.exe"), (Some("dotnet"), "Zeta.dll"), (Some("some-program"), "input.dll")] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = is_there(&folder.path().join(file_name)).expect("the folder is writable");
        let start_target = command.map_or_else(|| target(&path, &[]), |host| target(host, &[&path]));
        let case = format!("{start_target:?}");
        let shell = shell_with(folder, start_target).expect("the shell can be set up");

        // Act
        let started = shell.debugging.start_running();

        // Assert
        assert!(started.is_ok(), "{case}: {started:?}");
        assert_eq!(shell.consoles.asked().len(), 1, "{case}");
    }
}
