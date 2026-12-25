//! Integration tests for [`ProcessMeter`].

use std::{
    hint::black_box,
    io::{self, ErrorKind},
    process::{self, Command, Stdio},
};

use rustide_platform::{ProcessMeter, processor_count};

/// How much memory a test takes to see the number grow.
const TAKEN_BYTES: usize = 64 * 1024 * 1024;

/// Returns a program that runs until its input ends.
fn waiting_program() -> Command {
    let mut command = if cfg!(windows) {
        let mut findstr = Command::new("findstr");
        findstr.arg("nothing");
        findstr
    } else {
        Command::new("cat")
    };
    command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    command
}

/// Covers DIAGTOOLS-041 and DIAGTOOLS-112.
#[test]
fn read_when_the_process_takes_memory_should_return_more_private_bytes() {
    // Arrange
    let meter = ProcessMeter::open(process::id()).expect("a process can measure itself");
    let before = meter.read().expect("the numbers can be read").expect("this process runs");
    let taken = black_box(vec![1_u8; TAKEN_BYTES]);

    // Act
    let after = meter.read().expect("the numbers can be read").expect("this process runs");

    // Assert
    let growth = after.private_bytes.saturating_sub(before.private_bytes);
    assert!(before.private_bytes > 0);
    assert!(growth >= u64::try_from(taken.len() / 2).expect("the size fits"), "grew by {growth} bytes");
}

/// Covers DIAGTOOLS-045.
#[test]
fn read_when_the_process_works_should_return_more_processor_time() {
    // Arrange
    let meter = ProcessMeter::open(process::id()).expect("a process can measure itself");
    let before = meter.read().expect("the numbers can be read").expect("this process runs").processor_time;
    let mut work = 0_u64;

    // Act
    let mut after = before;
    while after <= before {
        work = (0..1_000_000_u64).fold(work, |sum, number| black_box(sum.wrapping_add(number)));
        after = meter.read().expect("the numbers can be read").expect("this process runs").processor_time;
    }

    // Assert
    assert!(after > before);
}

#[test]
fn read_when_the_process_has_ended_should_return_none() {
    // Arrange
    let mut program = waiting_program().spawn().expect("the program starts");
    let meter = ProcessMeter::open(program.id()).expect("a program of ours can be measured");
    let while_running = meter.read().expect("the numbers can be read");
    drop(program.stdin.take());
    program.wait().expect("the program ends with its input");

    // Act
    let after_the_end = meter.read().expect("the end is no failure");

    // Assert
    assert!(while_running.is_some());
    assert_eq!(after_the_end, None);
}

#[test]
fn open_when_there_is_no_such_process_should_return_not_found() {
    // Act
    let result = ProcessMeter::open(u32::MAX);

    // Assert
    assert_eq!(result.map(drop).map_err(|error: io::Error| error.kind()), Err(ErrorKind::NotFound));
}

#[test]
fn processor_count_when_called_should_return_at_least_one() {
    // Act
    let count = processor_count();

    // Assert
    assert!(count.get() >= 1);
}
