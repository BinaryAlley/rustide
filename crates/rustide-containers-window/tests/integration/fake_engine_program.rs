//! Tests of [`FakeEngineProgram`], the program that every other test runs in place of a container engine's client.

use std::{
    io,
    process::{Child, Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

use rustide_containers_window::fixtures::{FakeEngineAnswer, FakeEngineProgram};

/// How long to wait for the program to get somewhere. It only guards against a test hanging; no test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(60);

/// Runs `program` with `arguments` and waits for it.
fn run(program: &FakeEngineProgram, arguments: &[&str]) -> io::Result<Output> {
    Command::new(program.path()).args(arguments).stdin(Stdio::null()).output()
}

/// Starts `program` with `arguments` and does not wait for it. What it prints is kept until somebody reads it.
fn start(program: &FakeEngineProgram, arguments: &[&str]) -> io::Result<Child> {
    Command::new(program.path()).args(arguments).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
}

/// Waits until `is_met` holds, and returns whether that happened.
fn wait_until(is_met: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline {
        if is_met() {
            return true;
        }
        thread::park_timeout(Duration::from_millis(20));
    }
    false
}

/// Returns whether exactly `count` runs of `program` have not ended.
fn is_running(program: &FakeEngineProgram, count: usize) -> bool {
    program.running().is_ok_and(|running| running == count)
}

/// Returns whether exactly `count` runs of `program` that never end have started their second program and have not ended.
fn is_hanging(program: &FakeEngineProgram, count: usize) -> bool {
    program.hanging_runs().is_ok_and(|hanging| hanging == count)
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

#[test]
fn held_when_the_program_is_run_should_print_everything_and_end_only_when_released() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    program.answer("container ls", FakeEngineAnswer::printing("listed\n").with_exit_code(4).held()).expect("the answer can be written");
    let mut run = start(&program, &["container", "ls"]).expect("the program can be started");
    let is_held = wait_until(|| program.held_runs().is_ok_and(|count| count == 1));
    let ended_before = run.try_wait().expect("the program can be asked");

    // Act
    let released = program.release();

    // Assert
    let output = run.wait_with_output().expect("the program ends");
    assert!(is_held && ended_before.is_none() && released.is_ok(), "held: {is_held}, ended: {ended_before:?}, released: {released:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), "listed");
    assert_eq!(output.status.code(), Some(4));
    assert!(wait_until(|| is_running(&program, 0)), "the run that ended still counts");
    assert_eq!(program.held_runs().expect("the runs can be looked at"), 0);
}

#[test]
fn release_when_no_run_waits_should_change_nothing() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    program.answer("container ls", FakeEngineAnswer::printing("listed\n")).expect("the answer can be written");

    // Act
    let released = program.release();

    // Assert
    let output = run(&program, &["container", "ls"]).expect("the program can be run");
    assert!(released.is_ok(), "{released:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), "listed");
    assert_eq!((program.running().expect("the runs can be looked at"), program.held_runs().expect("the runs can be looked at")), (0, 0));
}

#[test]
fn hanging_runs_when_a_run_only_waits_to_be_let_go_should_not_count_it() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    program.answer("container ls", FakeEngineAnswer::printing("listed\n").held()).expect("the answer can be written");
    let mut run = start(&program, &["container", "ls"]).expect("the program can be started");
    let is_held = wait_until(|| program.held_runs().is_ok_and(|count| count == 1));

    // Act
    let hanging = program.hanging_runs();

    // Assert
    let released = program.release();
    let status = run.wait();
    assert!(is_held && released.is_ok() && status.is_ok(), "held: {is_held}, released: {released:?}, status: {status:?}");
    assert_eq!(hanging.expect("the runs can be looked at"), 0);
}

#[test]
fn end_running_when_a_run_never_ends_should_end_it_with_what_it_started() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    program.answer("container ls", FakeEngineAnswer::hanging()).expect("the answer can be written");
    let mut run = start(&program, &["container", "ls"]).expect("the program can be started");
    let has_started = wait_until(|| is_hanging(&program, 1));

    // Act
    let ended = program.end_running();

    // Assert
    let status = run.wait().expect("the program ends");
    assert!(has_started && ended.is_ok(), "started: {has_started}, ended: {ended:?}");
    assert!(!status.success(), "{status:?}");
    assert!(wait_until(|| is_running(&program, 0)), "something that the run started still runs");
    assert!(is_hanging(&program, 0), "a run that was ended still counts as one that never ends");
}

#[test]
fn end_running_when_nothing_runs_should_change_nothing() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");

    // Act
    let ended = program.end_running();

    // Assert
    assert!(ended.is_ok(), "{ended:?}");
    assert_eq!(program.running().expect("the runs can be looked at"), 0);
}

#[test]
fn running_when_only_the_program_itself_was_ended_should_still_count_what_it_started() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    program.answer("container ls", FakeEngineAnswer::hanging()).expect("the answer can be written");
    let mut run = start(&program, &["container", "ls"]).expect("the program can be started");
    let has_started = wait_until(|| is_hanging(&program, 1));

    // Act
    let killed = run.kill();

    // Assert
    let status = run.wait();
    assert!(has_started && killed.is_ok() && status.is_ok(), "started: {has_started}, killed: {killed:?}, status: {status:?}");
    assert_eq!(program.running().expect("the runs can be looked at"), 1, "what the run started is not counted");
    assert!(program.end_running().is_ok() && wait_until(|| is_running(&program, 0)), "what the run started cannot be ended");
}

#[test]
fn drop_when_a_run_never_ends_should_end_it_and_take_the_folder_away() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    program.answer("container ls", FakeEngineAnswer::hanging()).expect("the answer can be written");
    let mut run = start(&program, &["container", "ls"]).expect("the program can be started");
    let has_started = wait_until(|| is_hanging(&program, 1));
    let folder = program.path().parent().map(ToOwned::to_owned).expect("the program is in a folder");

    // Act
    drop(program);

    // Assert
    let status = run.wait().expect("the program ends by itself");
    assert!(has_started && !status.success(), "started: {has_started}, status: {status:?}");
    assert!(!folder.exists(), "the folder of the program is still there");
}

#[test]
fn argument_lists_when_an_argument_holds_spaces_and_signs_should_keep_it_apart_from_the_others() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    let template = "{{json .}} {{json (.Label `com.docker.compose.project`)}}";

    // Act
    let output = run(&program, &["container", "ls", "--format", template]).expect("the program can be run");

    // Assert
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(program.argument_lists().expect("the runs can be read"), [["container", "ls", "--format", template]]);
    assert_eq!(program.calls().expect("the runs can be read"), [format!("container ls --format {template}")]);
}

#[test]
fn argument_lists_when_the_program_ran_several_times_should_list_each_run_in_the_order_in_which_they_began() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    let runs = [vec!["image", "ls", "--format", "json"], vec!["container", "rm", "--force", "0123456789ab"], vec!["container", "prune"]];

    // Act
    let outputs: Vec<io::Result<Output>> = runs.iter().map(|arguments| run(&program, arguments)).collect();

    // Assert
    assert!(outputs.iter().all(|output| output.as_ref().is_ok_and(|ended| ended.status.success())), "{outputs:?}");
    assert_eq!(program.argument_lists().expect("the runs can be read"), runs);
}

#[test]
fn argument_lists_when_the_program_never_ran_should_be_empty() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");

    // Act
    let runs = program.argument_lists();

    // Assert
    assert_eq!(runs.expect("the runs can be read"), Vec::<Vec<String>>::new());
}

#[test]
fn argument_lists_when_runs_begin_at_the_same_time_should_note_every_one_of_them_whole() {
    // Arrange
    let program = FakeEngineProgram::new().expect("the program can be written");
    let template = "{{json .}} {{json (.Label `com.docker.compose.project`)}}";
    let count = 12;

    // Act
    let started: Vec<io::Result<Child>> = (0..count).map(|_| start(&program, &["container", "ls", "--format", template])).collect();

    // Assert
    for child in started {
        let ended = child.expect("the program can be started").wait_with_output().expect("the program ends");
        assert_eq!(ended.status.code(), Some(0), "{ended:?}");
    }
    assert_eq!(program.argument_lists().expect("the runs can be read"), vec![["container", "ls", "--format", template]; count]);
}
