//! End-to-end tests of a session of several programs with the debugger that Rustide ships and the .NET SDK (DEBUGRUN-152 to DEBUGRUN-166): a small program of
//! our own is built and debugged twice at the same time, through the commands of the debugger. What they need is told in `real_debugger_options.rs`.

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_debug_adapter::DebugAdapterLaunchOptions;
use rustide_editor_view::register_text_editor;
use rustide_host_protocol::{BuildOutcome, StartTarget};
use rustide_user_interface::DETACHING_OBSTACLE;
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

/// Returns whether `outcome` says that detaching is not implemented, and why.
fn is_obstacle_told(outcome: &CommandOutcome) -> bool {
    matches!(outcome, CommandOutcome::NotImplemented { message } if message.contains(DETACHING_OBSTACLE))
}

/// Covers DEBUGRUN-161 and DEBUGRUN-166 with the debugger that Rustide ships: Detach All refuses, whether the programs run or are paused, and both are debugged
/// as before and still there.
#[test]
fn real_debugger_when_detach_all_is_run_should_refuse_and_debug_both_programs_as_before() {
    for state in ["running", "paused"] {
        // Arrange
        let shell = start_both().expect("both programs run");
        let processes = listed(&shell, "processId");
        if state == "paused" {
            shell.run(BREAK_ALL);
        }
        let is_there = shell.wait_until(|waiting| listed(waiting, "state") == [state, state]);

        // Act
        let outcome = shell.run("debug.detach-all");
        shell.settle();
        let afterwards = (listed(&shell, "state"), listed(&shell, "processId"), of_starts(&shell, "state"));
        shell.run(CONTINUE);
        for name in ["Alpha", "Zeta"] {
            fs::write(shell.path_of(&format!("{name}/go.txt")), "go").expect("the program can be told to go on");
        }
        let has_ended = shell.wait_until(|waiting| waiting.state("debug.session")["state"] == "stopped");

        // Assert
        let look = format!("{state}: {}, {}", shell.state("debug.programs"), shell.state("debug.starts"));
        assert!(is_there && is_obstacle_told(&outcome), "{outcome:?}, {look}");
        assert_eq!(afterwards, (vec![json!(state), json!(state)], processes, vec![json!("running"), json!("running")]), "{look}");
        assert!(has_ended, "{look}");
        assert_eq!(of_starts(&shell, "exitCode"), [json!(5), json!(5)], "{look}");
    }
}

/// Covers DEBUGRUN-152, DEBUGRUN-154, DEBUGRUN-155, DEBUGRUN-158 and DEBUGRUN-161 with the debugger that Rustide ships: both programs pause and go on together.
/// Detaching one of them from the pause is refused, both stay paused and debugged, and then each runs to its own end, one after the other.
#[test]
fn real_debugger_when_one_of_two_paused_programs_is_to_be_detached_should_refuse_and_keep_both() {
    // Arrange
    let shell = start_both().expect("both programs run");
    let processes = listed(&shell, "processId");
    let zeta = processes.get(1).map_or_default(ToString::to_string);

    // Act
    shell.run(BREAK_ALL);
    let have_paused = shell.wait_until(|waiting| listed(waiting, "state") == ["paused", "paused"]);
    let refused = run(&shell, "debug.detach-program", &[("processId", &zeta)]);
    shell.settle();
    let afterwards = (listed(&shell, "state"), listed(&shell, "processId"));
    shell.run(CONTINUE);
    fs::write(shell.path_of("Zeta/go.txt"), "go").expect("Zeta can be told to go on");
    let has_zeta_finished = shell.wait_until(|waiting| of_starts(waiting, "state") == ["running", "ended"] && listed(waiting, "state") == ["running"]);
    let has_told = fs::read_to_string(shell.path_of("Zeta/done.txt")).is_ok_and(|text| text == "told");
    fs::write(shell.path_of("Alpha/go.txt"), "go").expect("Alpha can be told to go on");
    let has_ended = shell.wait_until(|waiting| waiting.state("debug.session")["state"] == "stopped");

    // Assert
    let look = format!("{}, {}, {:#?}", shell.state("debug.programs"), shell.state("debug.starts"), shell.lines());
    assert_ne!(processes.first(), processes.get(1), "{look}");
    assert!(is_obstacle_told(&refused), "{refused:?}, {look}");
    assert_eq!(afterwards, (vec![json!("paused"), json!("paused")], processes), "{look}");
    assert_eq!([have_paused, has_zeta_finished, has_told, has_ended], [true; 4], "{look}");
    assert_eq!(shell.state("debug.session")["lastEnd"]["exitCode"], json!(5), "{look}");
}

/// Covers DEBUGRUN-152 and DEBUGRUN-161 with the debugger that Rustide ships: a program that is terminated ends at once while the other runs on, and Stop
/// Debugging ends that one. Neither comes to its own end.
#[test]
fn real_debugger_when_one_of_two_programs_is_terminated_should_end_it_alone_and_the_other_with_the_session() {
    // Arrange
    let shell = start_both().expect("both programs run");
    let alpha = listed(&shell, "processId").first().map_or_default(ToString::to_string);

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
