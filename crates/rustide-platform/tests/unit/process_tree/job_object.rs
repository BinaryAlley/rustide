//! Unit tests for [`JobObject`].

use std::{
    io::Read as _,
    os::windows::io::AsHandle as _,
    process::{Command, ExitStatus, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use windows_sys::Win32::System::Threading::CREATE_SUSPENDED;

use crate::{
    background_process::hide_console_window_with_flags,
    process_tree::job_object::{JobObject, assign, create_job},
};

/// How long a test waits for a program to end before it fails. A working job never makes a test wait this long.
const PATIENCE: Duration = Duration::from_secs(20);

#[test]
fn spawn_when_the_command_is_started_again_without_a_job_should_let_it_run_too() {
    // Arrange
    let mut command = Command::new("cmd");
    command.args(["/d", "/c", "exit 0"]);

    // Act
    let spawned = JobObject::spawn(&mut command);

    // Assert
    let (mut program, _job) = spawned.expect("the shell can be started");
    let statuses = [program.wait(), command.status()];
    assert!(statuses.iter().all(|status| status.as_ref().is_ok_and(ExitStatus::success)), "{statuses:?}");
}

/// When Rustide crashes, Windows closes its handle to the job. A program that does not run yet would otherwise stay for ever, and keep the files open that it
/// inherited.
#[test]
fn create_job_when_its_handle_closes_before_the_program_runs_should_end_the_program() {
    // Arrange
    let mut command = Command::new("cmd");
    command.args(["/d", "/c", "exit 0"]).stdout(Stdio::piped());
    hide_console_window_with_flags(&mut command, CREATE_SUSPENDED);
    let job = create_job().expect("a job can be created");
    let mut program = command.spawn().expect("the shell can be started");
    let assigned = assign(job.as_handle(), program.as_handle());
    let mut output = program.stdout.take().expect("the output is piped");
    let (sender, receiver) = mpsc::channel();
    let reader = thread::spawn(move || sender.send(output.read_to_end(&mut Vec::new()).is_ok()));

    // Act
    drop(job);

    // Assert
    let has_ended = receiver.recv_timeout(PATIENCE);
    // Nothing is left behind when the test fails.
    let _is_killed = program.kill();
    let _is_sent = reader.join();
    assert!(assigned.is_ok(), "{assigned:?}");
    assert_eq!(has_ended, Ok(true), "the output of the program is closed");
}
