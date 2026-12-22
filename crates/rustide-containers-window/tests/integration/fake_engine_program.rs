//! Tests of [`FakeEngineProgram`], the program that every other test runs in place of a container engine's client.

use std::{
    io,
    process::{Command, Output, Stdio},
};

use rustide_containers_window::fixtures::{FakeEngineAnswer, FakeEngineProgram};

/// Runs `program` with `arguments` and waits for it.
fn run(program: &FakeEngineProgram, arguments: &[&str]) -> io::Result<Output> {
    Command::new(program.path()).args(arguments).stdin(Stdio::null()).output()
}

#[test]
fn answer_when_the_program_is_run_with_the_command_should_print_the_output_and_note_the_run() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    program.answer("container ls", FakeEngineAnswer::printing("{\"ID\":\"0123456789ab\"}\n")).expect("the answer can be written");

    // Act
    let output = run(&program, &["container", "ls", "--all", "--format", "json"]).expect("the program can be run");

    // Assert
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), "{\"ID\":\"0123456789ab\"}");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(program.calls().expect("the runs can be read"), ["container ls --all --format json"]);
}

#[test]
fn answer_when_it_has_an_error_output_and_a_code_should_make_the_program_fail_with_both() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    let answer = FakeEngineAnswer::printing("").with_error_output("the engine is not running\n").with_exit_code(3);
    program.answer("image ls", answer).expect("the answer can be written");

    // Act
    let output = run(&program, &["image", "ls"]).expect("the program can be run");

    // Assert
    assert_eq!(String::from_utf8_lossy(&output.stderr).trim_end(), "the engine is not running");
    assert!(output.stdout.is_empty(), "{:?}", output.stdout);
    assert_eq!(output.status.code(), Some(3));
}

#[test]
fn answer_when_a_later_one_replaces_it_should_give_only_the_later_one() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    program.answer("container ls", FakeEngineAnswer::printing("first\n").with_exit_code(2)).expect("the answer can be written");
    program.answer("container ls", FakeEngineAnswer::printing("second\n")).expect("the answer can be written");

    // Act
    let output = run(&program, &["container", "ls"]).expect("the program can be run");

    // Assert
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), "second");
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn answer_when_the_command_is_not_two_words_should_be_refused() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");

    // Act
    let refused = ["ls", "container ls --all", "container ../ls", "Container ls", ""].map(|command| program.answer(command, FakeEngineAnswer::printing("x")));

    // Assert
    for answer in refused {
        assert_eq!(answer.map_err(|error| error.kind()), Err(io::ErrorKind::InvalidInput));
    }
}

#[test]
fn calls_when_the_program_has_no_answer_for_a_command_should_still_note_the_run_and_print_nothing() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");

    // Act
    let outputs = [["container", "start", "0123456789ab"], ["container", "stop", "0123456789ab"]].map(|arguments| run(&program, &arguments));

    // Assert
    for output in outputs {
        let output = output.expect("the program can be run");
        assert!(output.stdout.is_empty() && output.stderr.is_empty() && output.status.success(), "{output:?}");
    }
    assert_eq!(program.calls().expect("the runs can be read"), ["container start 0123456789ab", "container stop 0123456789ab"]);
}

#[test]
fn calls_when_the_program_never_ran_should_be_empty() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");

    // Act
    let calls = program.calls();

    // Assert
    assert_eq!(calls.expect("the runs can be read"), Vec::<String>::new());
}
