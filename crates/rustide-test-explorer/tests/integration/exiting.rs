//! Integration tests for what is left of the processes that find and run tests: nothing, however a run ends and however Rustide ends (TESTEXP-039,
//! EXITING-004 and EXITING-011). The processes are real ones here, of a program that goes on when its input is closed, so that only force ends it.

use std::{
    io::{self, BufReader, Read as _},
    path::PathBuf,
    process::{Command, Stdio},
    sync::Arc,
    thread,
    time::Duration,
};

use async_channel::{Receiver, Sender};
use rustide_platform::ProcessTree;
use rustide_test_explorer::TestExplorerOptions;
use rustide_user_interface::{ExitProgress, SolutionBuildEvent, exit_progress, exit_rustide, exit_works};
use rustide_workspace::{
    HostConnection, HostLaunchOptions, WorkspaceError,
    fixtures::{FakeLanguageHost, FakeTestHostProgram},
};
use serde_json::json;

use crate::{
    running_tests::{has_ended, shell_with_found_tests},
    test_explorer_shell::{CANCEL_LIMIT, RUN_STATE, TestExplorerShell},
};

/// The shell with test hosts that are real processes. None of them ever answers, and none ends by itself while a test looks at it.
struct ProcessShell {
    /// The shell.
    shell: TestExplorerShell,
    /// Gets a word for each process that is there and whose connection is about to be handed over.
    arrivals: Receiver<()>,
    /// Lets one connection each be handed over.
    gate: Sender<()>,
    /// Gets a word for each process that is gone with everything it started.
    departures: Receiver<()>,
    /// The program of the processes; it lives as long as the shell.
    _program: FakeTestHostProgram,
}

impl ProcessShell {
    /// Sets up the shell with no solution open.
    ///
    /// # Errors
    ///
    /// Returns why the program could not be written or the shell not be set up.
    fn new() -> Result<Self, String> {
        let program = FakeTestHostProgram::answering(&[], &[], &[]).map_err(|error| error.to_string())?;
        program.stay_on().map_err(|error| error.to_string())?;
        let (arrived, arrivals) = async_channel::unbounded();
        let (gate, passes) = async_channel::unbounded::<()>();
        let (departed, departures) = async_channel::unbounded();
        let launch = program.launch_options();
        let options = TestExplorerOptions::with_connection(move || {
            let connection = start_process(&launch, departed.clone())?;
            // A test that is over lets every connection pass.
            let _is_told = arrived.send_blocking(());
            let _pass = passes.recv_blocking();
            Ok(connection)
        });
        let no_language_host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let shell = TestExplorerShell::with_options(FakeLanguageHost::default(), options.with_cancel_limit(CANCEL_LIMIT), no_language_host)?;
        Ok(Self { shell, arrivals, gate, departures, _program: program })
    }

    /// Waits until another process is there, whose connection is not handed over yet, and returns whether that happened in time.
    fn wait_for_a_process(&self) -> bool {
        self.shell.wait_until(|_| self.arrivals.try_recv().is_ok())
    }

    /// Lets the connection of the process that is there, or comes next, be handed over.
    fn open_gate(&self) {
        // The channel has no limit and its other end is with the options of the shell.
        let _is_open = self.gate.try_send(());
    }

    /// Waits until another process is gone with everything it started, and returns whether that happened in time.
    fn wait_until_a_process_is_gone(&self) -> bool {
        self.shell.wait_until(|_| self.departures.try_recv().is_ok())
    }
}

/// Starts the program that `launch` names as a test host, and tells `departed` when it and everything it started are gone: they share the error output, whose
/// end is reached then and not before.
///
/// # Errors
///
/// Returns why the program could not be started.
fn start_process(launch: &HostLaunchOptions, departed: Sender<()>) -> Result<HostConnection, WorkspaceError> {
    let failed = |reason: String| WorkspaceError::HostStartFailed { reason };
    let mut command = Command::new(launch.dotnet_path());
    command.arg(launch.host_assembly_path()).arg("test").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let (process, streams) = ProcessTree::spawn(&mut command).map_err(|error: io::Error| failed(error.to_string()))?;
    let (Some(input), Some(output), Some(mut errors)) = (streams.stdin, streams.stdout, streams.stderr) else {
        return Err(failed("the program has no streams".to_owned()));
    };
    thread::spawn(move || {
        let mut text = Vec::new();
        drop(errors.read_to_end(&mut text));
        let _is_told = departed.send_blocking(());
    });
    Ok(HostConnection { reader: Box::new(BufReader::new(output)), writer: Box::new(input), process: Some(process) })
}

/// Exits Rustide in `shell` and lets what that starts settle.
fn exit(shell: &TestExplorerShell) {
    shell.context.update(exit_rustide);
    shell.context.run_until_parked();
}

/// Returns how far exiting is in `shell`.
fn progress(shell: &TestExplorerShell) -> ExitProgress {
    shell.context.read(exit_progress)
}

/// Covers TESTEXP-039: a host that is only being started when the time limit of Cancel is over is ended by force as soon as it is there, although nobody
/// waits for it any more by then.
#[test]
fn cancel_when_the_host_is_still_being_started_after_the_limit_should_end_it_as_soon_as_it_is_there() {
    // Arrange
    let mut processes = ProcessShell::new().expect("the shell can be set up");
    processes.shell.open_solution();
    let is_finding_host_there = processes.wait_for_a_process();
    processes.shell.run("test.run-all", &[]);
    let is_running_host_there = processes.wait_for_a_process();

    // Act
    processes.shell.run("test.cancel", &[]);
    let is_over = has_ended(&processes.shell);
    processes.open_gate();
    processes.open_gate();

    // Assert
    assert!(is_finding_host_there && is_running_host_there && is_over, "{}", processes.shell.state(RUN_STATE));
    assert_eq!(processes.shell.last_run("ending"), json!("cancelled"));
    assert!(processes.wait_until_a_process_is_gone(), "both hosts stayed behind");
    assert!(processes.wait_until_a_process_is_gone(), "a host stayed behind");
}

/// Covers TESTEXP-039 and EXITING-011: Rustide does not end while a host is only being started, and ends when that one is gone.
#[test]
fn exit_rustide_when_a_host_is_being_started_should_wait_for_it_and_end_it() {
    // Arrange
    let mut processes = ProcessShell::new().expect("the shell can be set up");
    processes.shell.open_solution();
    let is_there = processes.wait_for_a_process();

    // Act
    exit(&processes.shell);
    let while_it_starts = progress(&processes.shell);
    processes.open_gate();
    let has_exited = processes.shell.wait_until(|waiting| progress(waiting) == ExitProgress::Ended);

    // Assert
    assert!(is_there, "{}", processes.shell.state(RUN_STATE));
    assert_eq!(while_it_starts, ExitProgress::Finishing, "Rustide ends and leaves a process that is being started");
    assert!(has_exited && processes.wait_until_a_process_is_gone(), "the host stayed behind");
}

/// Covers TESTEXP-039: no process stays behind when Rustide exits or is ended by the operating system: not the one that finds tests, not the one of a run,
/// and not one that was given up because its solution was closed.
#[test]
fn exit_rustide_when_hosts_do_not_react_should_end_them_by_force() {
    for (case, is_run, is_closed, is_ended_by_system) in [
        ("tests are being found", false, false, false),
        ("tests run", true, false, false),
        ("the solution was closed", false, true, false),
        ("the operating system ends Rustide", true, false, true),
    ] {
        // Arrange
        let mut processes = ProcessShell::new().expect("the shell can be set up");
        processes.open_gate();
        processes.open_gate();
        processes.shell.open_solution();
        let mut are_there = processes.wait_for_a_process();
        if is_run {
            processes.shell.run("test.run-all", &[]);
            are_there &= processes.wait_for_a_process();
        }
        if is_closed {
            processes.shell.close_solution();
        }

        // Act
        if is_ended_by_system {
            processes.shell.context.quit();
        } else {
            exit(&processes.shell);
        }
        let has_exited = is_ended_by_system || processes.shell.wait_until(|waiting| progress(waiting) == ExitProgress::Ended);

        // Assert
        assert!(are_there && has_exited, "{case}: {}", processes.shell.state(RUN_STATE));
        for _ in 0..if is_run { 2 } else { 1 } {
            assert!(processes.wait_until_a_process_is_gone(), "{case}: a host stayed behind");
        }
    }
}

/// Covers TESTEXP-039 and TESTEXP-010: a build that ends while Rustide exits has the tests found again at any other time, and starts no process now.
#[test]
fn exit_rustide_when_a_build_ends_meanwhile_should_start_no_host() {
    // Arrange
    let (shell, _tests) = shell_with_found_tests();

    // Act
    exit(&shell);
    shell.report_build(SolutionBuildEvent::Ended { number: 1, has_succeeded: false, rebuilt_project_paths: Arc::default() });

    // Assert
    assert_eq!(shell.run_state("isFinding"), json!(false));
    assert!(shell.wait_until(|waiting| progress(waiting) == ExitProgress::Ended));
    assert!(shell.host.try_next_start().is_none(), "a host was started although Rustide exits");
}

/// Covers EXITING-004 and EXITING-011: what the feature finishes has a limit that Rustide allows, and takes no time when no host runs.
#[test]
fn exit_rustide_when_no_host_was_started_should_end_without_a_pause() {
    // Arrange
    let shell = TestExplorerShell::new().expect("the shell can be set up");
    let limit = shell.context.read(exit_works).iter().find(|(name, _)| *name == "Tests").map(|(_, limit)| *limit);

    // Act
    exit(&shell);

    // Assert
    assert!(limit.is_some_and(|longest| longest > Duration::ZERO && longest <= Duration::from_secs(10)), "{limit:?}");
    assert_eq!(progress(&shell), ExitProgress::Ended);
}
