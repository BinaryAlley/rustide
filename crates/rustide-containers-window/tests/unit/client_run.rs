//! Unit tests for running the client of a container engine once, against a program that stands in for it (CONTAINERS-010, CONTAINERS-011,
//! CONTAINERS-110, CONTAINERS-111, CONTAINERS-115 to CONTAINERS-117).

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{
    ContainerEngineClient,
    client_run::ClientRun,
    error::EngineError,
    fixtures::{FakeEngineAnswer, FakeEngineProgram},
    running_client::RunningClient,
};

/// A time that no client of these tests needs. It only guards against a test hanging.
const PATIENCE: Duration = Duration::from_secs(60);

/// Returns a run of `clients` with `arguments` that reads at most `output_limit` bytes of the output and 64 of the error output.
fn run(clients: Vec<ContainerEngineClient>, arguments: &[&str], output_limit: usize) -> ClientRun {
    ClientRun {
        clients,
        arguments: arguments.iter().map(|argument| (*argument).to_owned()).collect(),
        time_limit: PATIENCE,
        output_limit,
        error_limit: 64,
        keeps_cut_output: false,
    }
}

/// Covers CONTAINERS-010.
#[test]
fn finish_when_the_client_prints_and_ends_well_should_return_both_of_its_outputs_and_hand_over_the_arguments_as_a_list() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    program.answer("container ls", FakeEngineAnswer::printing("listed\n").with_error_output("a warning\n")).expect("the answer can be written");

    // Act
    let output = run(vec![program.client()], &["container", "ls", "--all", "--format", "json"], 1_024).finish(&RunningClient::default());

    // Assert
    let read = output.expect("the client ended well");
    assert_eq!((String::from_utf8_lossy(&read.output).trim_end(), String::from_utf8_lossy(&read.error_output).trim_end()), ("listed", "a warning"));
    assert!(!read.was_cut);
    assert_eq!(program.calls().expect("the runs can be read"), ["container ls --all --format json"]);
}

/// Covers CONTAINERS-011 and CONTAINERS-115.
#[test]
fn finish_when_a_client_cannot_be_started_should_use_the_next_one_and_say_so_when_there_is_none() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    program.answer("image ls", FakeEngineAnswer::printing("images\n")).expect("the answer can be written");
    let nameless = ContainerEngineClient::new("no-such-container-client");
    let gone = ContainerEngineClient::new(program.path().with_file_name("gone-program"));

    // Act
    let second_used = run(vec![nameless.clone(), gone.clone(), program.client()], &["image", "ls"], 1_024).finish(&RunningClient::default());
    let none_there = run(vec![nameless, gone], &["image", "ls"], 1_024).finish(&RunningClient::default());
    let none_named = run(Vec::new(), &["image", "ls"], 1_024).finish(&RunningClient::default());

    // Assert
    assert_eq!(second_used.map(|read| String::from_utf8_lossy(&read.output).trim_end().to_owned()), Ok("images".to_owned()));
    assert_eq!((none_there.err(), none_named.err()), (Some(EngineError::NoClient), Some(EngineError::NoClient)));
}

/// Covers CONTAINERS-017, CONTAINERS-018 and CONTAINERS-115: when the one client that is named cannot be started, the run says that there is no client,
/// whatever it is named with: nothing, a name that no program has, or a script that is not where its name says. For such a script Windows would start
/// its command interpreter, whose complaint is not the error of a client.
#[test]
fn finish_when_the_only_client_cannot_be_started_should_say_that_there_is_no_client() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let cases = [
        ("nothing", PathBuf::new()),
        ("a name that no program has", PathBuf::from("this-program-does-not-exist-anywhere")),
        ("a script that is not in its folder", folder.path().join("missing-client.cmd")),
        ("a script below a folder that is not there", Path::new("this-folder-does-not-exist-anywhere").join("sample-client.bat")),
    ];

    for (case, path) in cases {
        // Act
        let output = run(vec![ContainerEngineClient::new(path)], &["container", "ls"], 1_024).finish(&RunningClient::default());

        // Assert
        assert_eq!(output.err(), Some(EngineError::NoClient), "case: {case}");
    }
}

/// Covers CONTAINERS-116: the client's error text is passed on, cleaned.
#[test]
fn finish_when_the_client_ends_with_an_error_code_should_fail_with_its_cleaned_error_text() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    let answer = FakeEngineAnswer::printing("half a list\n")
        .with_error_output("\u{1b}[31mCannot connect to the engine.\u{1b}[0m\r\nIs it running?\r\n")
        .with_exit_code(1);
    program.answer("container ls", answer).expect("the answer can be written");
    program.answer("image ls", FakeEngineAnswer::printing("").with_exit_code(125)).expect("the answer can be written");

    // Act
    let with_text = run(vec![program.client()], &["container", "ls"], 1_024).finish(&RunningClient::default());
    let without_text = run(vec![program.client()], &["image", "ls"], 1_024).finish(&RunningClient::default());

    // Assert
    assert_eq!(with_text.err(), Some(EngineError::Failed { client_error: "Cannot connect to the engine.\nIs it running?".to_owned() }));
    assert_eq!(without_text.err(), Some(EngineError::Failed { client_error: String::new() }));
}

/// Covers CONTAINERS-110 and CONTAINERS-117: a client that prints nothing and never ends is ended, and the run says so.
#[test]
fn finish_when_the_client_never_ends_should_end_it_and_say_that_it_took_too_long() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    program.answer("container ls", FakeEngineAnswer::hanging()).expect("the answer can be written");
    let hanging = ClientRun { time_limit: Duration::from_millis(300), ..run(vec![program.client()], &["container", "ls"], 1_024) };

    // Act
    let output = hanging.finish(&RunningClient::default());

    // Assert
    assert_eq!(output.err(), Some(EngineError::TimedOut));
}

/// Covers CONTAINERS-111: the boundaries of both sizes.
#[test]
fn finish_when_the_client_prints_more_than_is_read_should_throw_away_what_was_read() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    program.answer("container ls", FakeEngineAnswer::printing("x".repeat(100))).expect("the answer can be written");
    program.answer("image ls", FakeEngineAnswer::printing("ok").with_error_output("e".repeat(65))).expect("the answer can be written");
    program.answer("image history", FakeEngineAnswer::printing("ok").with_error_output("e".repeat(64))).expect("the answer can be written");

    // Act
    let at_the_limit = run(vec![program.client()], &["container", "ls"], 100).finish(&RunningClient::default());
    let over_the_limit = run(vec![program.client()], &["container", "ls"], 99).finish(&RunningClient::default());
    let error_over_the_limit = run(vec![program.client()], &["image", "ls"], 100).finish(&RunningClient::default());
    let error_at_the_limit = run(vec![program.client()], &["image", "history"], 100).finish(&RunningClient::default());

    // Assert
    assert_eq!(at_the_limit.map(|read| read.output.len()), Ok(100));
    assert_eq!(over_the_limit.err(), Some(EngineError::TooMuchOutput));
    assert_eq!(error_over_the_limit.err(), Some(EngineError::TooMuchOutput));
    assert_eq!(error_at_the_limit.map(|read| read.error_output.len()), Ok(64));
}

/// Covers CONTAINERS-111: a log is not thrown away; reading stops at the limit.
#[test]
fn finish_when_the_run_keeps_what_was_cut_should_return_the_output_up_to_the_limit() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    program.answer("container logs", FakeEngineAnswer::printing("0123456789".repeat(10))).expect("the answer can be written");
    let keeping = ClientRun { keeps_cut_output: true, ..run(vec![program.client()], &["container", "logs"], 25) };

    // Act
    let output = keeping.finish(&RunningClient::default());

    // Assert
    let read = output.expect("what was read is kept");
    assert_eq!((String::from_utf8_lossy(&read.output).into_owned(), read.was_cut), ("0123456789012345678901234".to_owned(), true));
}

/// Covers CONTAINERS-111: when one output of a log is cut, what the client printed to the other one before that is kept as it is, and nothing is added to it.
#[test]
fn finish_when_one_output_is_cut_should_keep_the_other_one() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    let long = "0123456789".repeat(10_000);
    program.answer("container logs", FakeEngineAnswer::printing(long).with_error_output("a warning\n")).expect("the answer can be written");
    let keeping = ClientRun { keeps_cut_output: true, ..run(vec![program.client()], &["container", "logs"], 25) };

    // Act
    let output = keeping.finish(&RunningClient::default());

    // Assert
    let read = output.expect("what was read is kept");
    assert_eq!((read.output.len(), read.was_cut), (25, true));
    assert_eq!(String::from_utf8_lossy(&read.error_output).trim_end(), "a warning");
}

/// Covers CONTAINERS-014 and CONTAINERS-118: a read that was ended starts no program.
#[test]
fn finish_when_the_run_was_ended_before_it_began_should_start_no_program() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    let running = RunningClient::default();
    running.end();

    // Act
    let output = run(vec![program.client()], &["container", "ls"], 1_024).finish(&running);

    // Assert
    assert_eq!(output.err(), Some(EngineError::Failed { client_error: String::new() }), "a run that was ended fails without a text of the client");
    assert_eq!(program.calls().expect("the runs can be read"), Vec::<String>::new());
}

/// Covers CONTAINERS-016 and CONTAINERS-017: when the client that the environment variable names cannot be started, the run names that program, cleaned and
/// without the folders of its path, and not the two that Rustide did not look for.
#[test]
fn finish_when_the_client_that_the_variable_names_cannot_be_started_should_name_that_program() {
    // Arrange
    let named = "No container engine client was found. RUSTIDE_CONTAINER_CLIENT names the program this-program-does-not-exist-anywhere, and Rustide looks for no other.";
    let unnamed = "No container engine client was found. RUSTIDE_CONTAINER_CLIENT is set but names no program, and Rustide looks for no other.";
    let cases = [
        ("a program", "this-program-does-not-exist-anywhere", named),
        ("a program with characters for a terminal", "this-program-\u{1b}[31mdoes-not-exist-\u{202e}anywhere", named),
        ("a program in a folder", "no-such-folder/of-somebody/this-program-does-not-exist-anywhere", named),
        ("nothing", "", unnamed),
        ("only what cleaning removes", "\u{1b}[31m\u{202e}", unnamed),
    ];

    for (case, value, expected) in cases {
        // Act
        let clients = ContainerEngineClient::from_variable(Some(OsString::from(value)));
        let output = run(clients, &["container", "ls"], 1_024).finish(&RunningClient::default());

        // Assert
        assert_eq!(output.err().map(|error| error.to_string()).as_deref(), Some(expected), "case: {case}");
    }
}
