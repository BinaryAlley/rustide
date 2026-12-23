//! Behavior tests of the real `rustide-cli console --window` on Windows, where it works in the console of its window (STARTBAR-023). The console of these
//! tests has no window, so that none opens while they run.
#![cfg(windows)]

use std::{
    io::Read as _,
    path::Path,
    process::{Child, Stdio},
    thread,
    time::{Duration, Instant},
};

use rustide_platform::hide_console_window;

use crate::rustide_cli_program::rustide_cli;

/// How long a test waits for the program of the console host to have run.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

/// A console host that is stopped when its test is over, because it waits for an Enter that nobody presses.
struct RunningHost {
    /// The process of the console host.
    process: Child,
}

impl Drop for RunningHost {
    fn drop(&mut self) {
        // A console host that has ended already cannot be stopped, which is fine here.
        let _stopped = self.process.kill();
        let _status = self.process.wait();
    }
}

/// Waits until the file at `path` exists, and returns whether it does.
fn wait_for_file(path: &Path) -> bool {
    let deadline = Instant::now() + WAIT_LIMIT;
    while !path.exists() && Instant::now() < deadline {
        thread::park_timeout(Duration::from_millis(5));
    }
    path.exists()
}

/// Covers STARTBAR-023: with `--window` the program works in the console of the console host's window, and neither of the two uses the standard streams
/// of the console host, which may be those of an agent. The program writes a line first and makes a file then, so once the file is there, the line has
/// gone wherever the program writes.
#[test]
fn main_when_run_with_window_should_give_the_program_the_console_and_leave_the_standard_streams_alone() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let mark = folder.path().join("ran.txt");
    let mut command = rustide_cli();
    command.args(["console", "--window", "--", "cmd", "/c", "echo", "written-by-the-program&echo", "ran>"]).arg(&mark);
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    hide_console_window(&mut command);

    // Act
    let mut host = RunningHost { process: command.spawn().expect("the console host starts") };
    let has_run = wait_for_file(&mark);
    let _stopped = host.process.kill();
    let mut written = String::new();
    let was_read = host.process.stdout.take().map(|mut output| output.read_to_string(&mut written).map_err(|error| error.to_string()));

    // Assert
    assert!(has_run, "the program did not run");
    assert_eq!((was_read, written.as_str()), (Some(Ok(0)), ""), "something was written to the standard output of the console host");
}
