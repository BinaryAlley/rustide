//! End-to-end tests of a session of several programs with the debugger that Rustide ships and the .NET SDK (DEBUGRUN-152 to DEBUGRUN-166): a small program of
//! our own is built and debugged twice at the same time, through the commands of the debugger. What they need is told in `real_debugger_options.rs`.

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_debug_adapter::DebugAdapterLaunchOptions;
use rustide_editor_view::register_text_editor;
use rustide_host_protocol::{BuildOutcome, StartTarget};
use serde_json::{Value, json};

use crate::{
    build_shell::BuildShell,
    debugging_shell::{BREAK_ALL, CONTINUE, START, STOP_DEBUGGING},
    launch_profiles::{TWO_DEBUGGED, choose_both, of_starts, run},
    real_debugger_options::{build_program, dotnet},
};

/// The program that is debugged twice. Each copy says that it is there, waits for a file in its own folder, at most about two minutes, and leaves one there.
const PROGRAM: &str = "namespace Shop.App;

internal static class Program
{
    private static int Main()
    {
        System.IO.File.WriteAllText(\"open.txt\", \"open\");
        int turn = 0;
        while (!System.IO.File.Exists(\"go.txt\") && turn < 6000)
        {
            System.Threading.Thread.Sleep(20);
            turn++;
        }
        System.Console.WriteLine(\"goes on\");
        System.IO.File.WriteAllText(\"done.txt\", turn < 6000 ? \"told\" : \"never told\");
        return 5;
    }
}
";

/// The solution of the two projects.
const SOLUTION: &str = "<Solution>\n  <Project Path=\"Alpha/Alpha.csproj\" />\n  <Project Path=\"Zeta/Zeta.csproj\" />\n</Solution>\n";

/// Returns the field `field` of each program in the state `debug.programs`.
fn listed(shell: &BuildShell, field: &str) -> Vec<Value> {
    let programs = shell.state("debug.programs").get("programs").and_then(Value::as_array).cloned().unwrap_or_default();
    programs.iter().map(|program| program.get(field).cloned().unwrap_or_default()).collect()
}

/// Sets up a shell in which both projects start the real program, each in its own folder, and starts both with the real debugger. Only the build of the
/// solution is played, because the program is built already.
///
/// # Errors
///
/// Returns what did not happen.
fn start_both() -> Result<BuildShell, String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let assembly = build_program(PROGRAM, &folder.path().join("Program"), "Debug")?;
    let target_in = |name: &str| StartTarget {
        command: dotnet().to_string_lossy().into_owned(),
        arguments: vec![assembly.to_string_lossy().into_owned()],
        working_directory: folder.path().join(name).to_string_lossy().into_owned(),
        is_console_program: true,
    };
    let projects = [("Alpha/Alpha.csproj", Some(target_in("Alpha"))), ("Zeta/Zeta.csproj", Some(target_in("Zeta")))];
    let shell = BuildShell::with_programs_in(folder, SOLUTION, &projects, |options| options.with_debugger(DebugAdapterLaunchOptions::from_environment()))?;
    shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
    fs::write(shell.path_of("Shop.slnLaunch.user"), TWO_DEBUGGED).map_err(|error| error.to_string())?;
    choose_both(&shell, TWO_DEBUGGED)?;
    let outcome = shell.run(START);
    let mut build = shell.take_started_build().map_err(|error| format!("{error}: {outcome:?}"))?;
    build.send_response(BuildOutcome::Succeeded, [1, 0, 1, 0]).map_err(|error| error.to_string())?;
    let are_there = shell.wait_until(|waiting| {
        listed(waiting, "state") == ["running", "running"]
            && ["Alpha/open.txt", "Zeta/open.txt"].iter().all(|file| waiting.path_of(file).exists())
            && listed(waiting, "processId").iter().all(Value::is_u64)
    });
    if are_there { Ok(shell) } else { Err(format!("not both run: {}", shell.state("debug.programs"))) }
}

/// Covers DEBUGRUN-152, DEBUGRUN-154, DEBUGRUN-155, DEBUGRUN-158 and DEBUGRUN-161 with the debugger that Rustide ships: both programs pause and go on together;
/// one that is detached from the pause runs on to its own end while the other stays paused, and that one then runs to its end in the session.
#[test]
fn real_debugger_when_one_of_two_paused_programs_is_detached_should_let_it_run_on_and_keep_the_other() {
    // Arrange
    let shell = start_both().expect("both programs run");
    let processes = listed(&shell, "processId");
    let zeta = processes.get(1).map(ToString::to_string).unwrap_or_default();

    // Act
    shell.run(BREAK_ALL);
    let have_paused = shell.wait_until(|waiting| listed(waiting, "state") == ["paused", "paused"]);
    let detached = run(&shell, "debug.detach-program", &[("processId", &zeta)]);
    let is_let_go = shell.wait_until(|waiting| of_starts(waiting, "state") == ["running", "detached"] && listed(waiting, "state") == ["paused"]);
    fs::write(shell.path_of("Zeta/go.txt"), "go").expect("Zeta can be told to go on");
    let has_zeta_finished = shell.wait_until(|waiting| fs::read_to_string(waiting.path_of("Zeta/done.txt")).is_ok_and(|text| text == "told"));
    let while_zeta_ran = listed(&shell, "state");
    shell.run(CONTINUE);
    fs::write(shell.path_of("Alpha/go.txt"), "go").expect("Alpha can be told to go on");
    let has_ended = shell.wait_until(|waiting| waiting.state("debug.session")["state"] == "stopped");

    // Assert
    let look = format!("{}, {}, {:#?}", shell.state("debug.programs"), shell.state("debug.starts"), shell.lines());
    assert_ne!(processes.first(), processes.get(1), "{look}");
    assert_eq!(detached, CommandOutcome::Completed, "{look}");
    assert_eq!([have_paused, is_let_go, has_zeta_finished, has_ended], [true; 4], "{look}");
    assert_eq!(while_zeta_ran, ["paused"], "{look}");
    assert_eq!(shell.state("debug.session")["lastEnd"]["exitCode"], json!(5), "{look}");
}

/// Covers DEBUGRUN-152 and DEBUGRUN-161 with the debugger that Rustide ships: a program that is terminated ends at once while the other runs on, and Stop
/// Debugging ends that one. Neither comes to its own end.
#[test]
fn real_debugger_when_one_of_two_programs_is_terminated_should_end_it_alone_and_the_other_with_the_session() {
    // Arrange
    let shell = start_both().expect("both programs run");
    let alpha = listed(&shell, "processId").first().map(ToString::to_string).unwrap_or_default();

    // Act
    let terminated = run(&shell, "debug.terminate-program", &[("processId", &alpha)]);
    let has_alpha_ended = shell.wait_until(|waiting| of_starts(waiting, "state") == ["ended", "running"] && listed(waiting, "state") == ["running"]);
    shell.run(STOP_DEBUGGING);
    let has_ended = shell.wait_until(|waiting| waiting.state("debug.session")["state"] == "stopped" && of_starts(waiting, "state") == ["ended", "ended"]);

    // Assert
    let look = format!("{}, {}", shell.state("debug.programs"), shell.state("debug.starts"));
    assert_eq!(terminated, CommandOutcome::Completed, "{look}");
    assert!(has_alpha_ended && has_ended, "{look}");
    assert!(["Alpha/done.txt", "Zeta/done.txt"].iter().all(|file| !shell.path_of(file).exists()), "{look}");
}
