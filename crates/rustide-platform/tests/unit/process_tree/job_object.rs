//! Unit tests for [`JobObject`].

use std::{
    env,
    error::Error,
    io::{self, BufRead as _, BufReader, Read as _},
    os::windows::io::AsHandle as _,
    process::{Command, ExitStatus, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use crate::process_tree::job_object::{JobObject, create_job};

/// How long a test waits for a program to end before it fails. A working job never makes a test wait this long.
const PATIENCE: Duration = Duration::from_secs(20);

/// The name of the test that runs itself in another process.
const CRASH_TEST: &str = "process_tree::job_object::tests::spawn_when_rustide_ends_meanwhile_should_leave_no_program_that_never_runs";

/// The environment variable that tells [`CRASH_TEST`] to be the process that ends while it starts programs.
const ENDING_PROCESS_VARIABLE: &str = "RUSTIDE_TEST_ENDING_PROCESS";

/// Starts programs on several threads without a pause, and returns while they go on once the input of this process is closed.
fn start_programs_until_the_input_ends() {
    for _ in 0..4 {
        thread::spawn(|| -> ! {
            loop {
                let _started = JobObject::spawn(Command::new("cmd").args(["/d", "/c", "exit 0"]).stdin(Stdio::null()));
            }
        });
    }
    let _length = io::stdin().read_to_end(&mut Vec::new());
}

/// Runs [`start_programs_until_the_input_ends`] in another process, which ends `delay` after it began, and returns whether all its programs then end too. Those
/// that do not are ended.
///
/// # Errors
///
/// Returns why the process could not be started, or what it wrote instead of running the test.
fn do_programs_end_with_their_starter(delay: Duration) -> Result<bool, Box<dyn Error>> {
    let mut command = Command::new(env::current_exe()?);
    command.args([CRASH_TEST, "--exact", "--nocapture"]).env(ENDING_PROCESS_VARIABLE, "1").stdin(Stdio::piped()).stdout(Stdio::piped());
    let (mut starter, job) = JobObject::spawn(&mut command)?;
    // The programs share the output, so it ends only when the last of them has ended.
    let mut output = BufReader::new(starter.stdout.take().ok_or("there is no output")?);
    let mut start = String::new();
    while !start.contains("running") {
        if output.read_line(&mut start)? == 0 {
            break;
        }
    }
    let (sender, receiver) = mpsc::channel();
    let reader = thread::spawn(move || sender.send(output.read_to_end(&mut Vec::new()).is_ok()));
    let has_ended_early = receiver.recv_timeout(delay).is_ok();
    drop(starter.stdin.take());
    let status = starter.wait()?;
    let have_programs_ended = receiver.recv_timeout(PATIENCE).is_ok();
    job.end()?;
    let _is_sent = reader.join();
    if start.contains("running 1 test") && !has_ended_early && status.success() { Ok(have_programs_ended) } else { Err(start.into()) }
}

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

/// A quick program can be done before it is put into its job.
#[test]
fn adopt_when_the_program_has_ended_already_should_not_fail() {
    // Arrange
    let mut program = Command::new("cmd").args(["/d", "/c", "exit 0"]).spawn().expect("the shell can be started");
    let status = program.wait();

    // Act
    let adopted = JobObject::adopt(create_job().expect("a job can be created"), program.as_handle());

    // Assert
    assert!(status.is_ok(), "{status:?}");
    assert!(adopted.is_ok_and(|job| job.wait_for_program().is_ok()));
}

/// Rustide can be closed while it starts Git. A program that stays without ever running keeps files and folders of the user busy.
#[test]
fn spawn_when_rustide_ends_meanwhile_should_leave_no_program_that_never_runs() {
    if env::var_os(ENDING_PROCESS_VARIABLE).is_some() {
        start_programs_until_the_input_ends();
        return;
    }
    for attempt in 0..15 {
        // Arrange
        let delay = Duration::from_millis(20 + attempt * 7 % 25);

        // Act
        let have_programs_ended = do_programs_end_with_their_starter(delay);

        // Assert
        assert!(matches!(have_programs_ended, Ok(true)), "attempt {attempt}: {have_programs_ended:?}");
    }
}
