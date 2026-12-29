//! Integration tests for [`end_process`], with a program that the test itself has started.

use std::{
    io::{self, ErrorKind},
    process::{Child, Command, Stdio},
};

use rustide_platform::end_process;

/// Starts a program that runs until its input ends.
fn start_waiting_program() -> io::Result<Child> {
    let mut command = if cfg!(windows) {
        let mut findstr = Command::new("findstr");
        findstr.arg("nothing");
        findstr
    } else {
        Command::new("cat")
    };
    command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
}

/// Covers MEMPROF-020.
#[test]
fn end_process_when_the_program_runs_should_end_it() {
    // Arrange
    let mut program = start_waiting_program().expect("the program starts");

    // Act
    let outcome = end_process(program.id(), &|| false);

    // Assert
    // Its input is taken away only when ending it has failed, so that the test cannot hang.
    if outcome.is_err() {
        drop(program.stdin.take());
    }
    let status = program.wait().expect("the program can be waited for");
    assert!(outcome.is_ok() && !status.success(), "{outcome:?} {status:?}");
}

/// Covers MEMPROF-020: a number that another program has got is left alone.
#[test]
fn end_process_when_the_number_belongs_to_another_program_should_leave_it_alone() {
    // Arrange
    let mut program = start_waiting_program().expect("the program starts");

    // Act
    let outcome = end_process(program.id(), &|| true);

    // Assert
    let status = program.try_wait().expect("the program can be asked");
    drop(program.stdin.take());
    program.wait().expect("the program can be waited for");
    assert_eq!(outcome.map_err(|error| error.kind()), Err(ErrorKind::NotFound));
    assert!(status.is_none(), "{status:?}");
}
