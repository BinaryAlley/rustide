//! The one place that starts `rustide-cli` as a program of its own for a test, so that no test can run the client of a container engine that is installed
//! on this computer (CONTAINERS-017), and tests of what the program makes of the variable that names the client.

use std::{
    ffi::OsStr,
    fs,
    io::{BufRead as _, BufReader, Write as _},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use rustide_containers_window::fixtures::{FakeEngineAnswer, FakeEngineProgram, container_id, container_line};
use serde_json::json;

use crate::{mcp_switch::write_settings, workbench_over_mcp::tool_call};

/// The variable that names the only client of a container engine that Rustide tries (CONTAINERS-017).
const CONTAINER_CLIENT_VARIABLE: &str = "RUSTIDE_CONTAINER_CLIENT";

/// A program that is nowhere.
const NO_PROGRAM: &str = "this-program-does-not-exist-anywhere";

/// How Cargo names the program that it built for these tests, in the source of a test.
const PROGRAM_MARK: &str = "CARGO_BIN_EXE";

/// The request that begins a session.
const INITIALIZE: &str =
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#;

/// How long to wait for the program to run the fake client. It only guards against a test hanging; no test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// How long the program that has answered gets to delete what a crash has left. It only guards against a test hanging.
const START_LIMIT: Duration = Duration::from_secs(20);

/// Returns the command that starts the `rustide-cli` that Cargo built for these tests. It names a client of a container engine that is nowhere, so the
/// program neither looks for the client that is installed on this computer nor runs it, whatever its agent asks for. Every test that starts the program
/// starts it with this.
pub(crate) fn rustide_cli() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rustide-cli"));
    command.env(CONTAINER_CLIENT_VARIABLE, NO_PROGRAM);
    command
}

/// Covers CONTAINERS-017: the tests that start Rustide as a program set the variable to a program that does not exist.
#[test]
fn rustide_cli_when_called_should_name_a_client_that_is_nowhere() {
    // Act
    let command = rustide_cli();

    // Assert
    let named: Vec<Option<&OsStr>> = command.get_envs().filter(|(name, _)| *name == CONTAINER_CLIENT_VARIABLE).map(|(_, value)| value).collect();
    assert_eq!(named, [Some(OsStr::new(NO_PROGRAM))]);
    assert!(!Path::new(NO_PROGRAM).exists(), "no file of that name is where the tests run");
}

/// Covers CONTAINERS-017: no other test file starts the program by itself, so none can leave the variable out.
#[test]
fn rustide_cli_when_a_test_starts_the_program_should_be_the_only_place_that_names_it() {
    // Arrange
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("integration");

    // Act
    let naming: Vec<String> = fs::read_dir(&tests)
        .expect("the folder of these tests can be read")
        .filter_map(Result::ok)
        .filter(|entry| fs::read_to_string(entry.path()).is_ok_and(|source| source.contains(PROGRAM_MARK)))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();

    // Assert
    assert_eq!(naming, ["rustide_cli_program.rs"]);
}

/// Covers MEMPROF-100: a Rustide without a window, too, deletes at its start what a crash has left of a heap snapshot. The program has a folder for temporary
/// files of its own here.
#[test]
fn rustide_cli_when_a_crash_has_left_a_heap_snapshot_should_delete_it_at_the_start() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let left = folder.path().join("rustide-heap-snapshot-1-0");
    fs::create_dir_all(&left).expect("a folder can be created");
    fs::write(left.join("told.heap"), "left").expect("a file can be written");
    write_settings(folder.path(), &json!({ "mcp.enabled": true })).expect("the settings can be written");
    let mut command = rustide_cli();
    for variable in ["TEMP", "TMP", "TMPDIR", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_RUNTIME_DIR"] {
        command.env(variable, folder.path());
    }
    command.arg("mcp").env("RUSTIDE_DOTNET", NO_PROGRAM);
    let mut process = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("the program can be started");
    let mut input = process.stdin.take().expect("the input is a pipe");
    let mut answers = BufReader::new(process.stdout.take().expect("the output is a pipe"));
    let mut answer = String::new();

    // Act
    input.write_all(format!("{INITIALIZE}\n").as_bytes()).expect("the program reads");
    answers.read_line(&mut answer).expect("the program answers");
    let deadline = Instant::now() + START_LIMIT;
    while Instant::now() < deadline && left.exists() {
        thread::park_timeout(Duration::from_millis(50));
    }
    drop(input);
    let ending = process.wait().expect("the program ends");

    // Assert
    assert!(answer.contains("protocolVersion") && ending.success(), "{answer} {ending}");
    assert!(!left.exists(), "nothing has deleted what the crash had left");
}

/// Covers CONTAINERS-017: the program that the variable names is the client that Rustide runs. The program is given no folder in which it could find
/// another one by its name.
#[test]
fn rustide_cli_when_the_variable_names_a_client_should_run_that_program_for_the_list() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let engine = FakeEngineProgram::new().expect("the fake client can be written");
    let listed = container_line(&container_id('a'), "web-shop", "sample/web-shop:1.0", "running", &[]);
    engine.answer("container ls", FakeEngineAnswer::printing(listed)).expect("the answer can be written");
    write_settings(folder.path(), &json!({ "mcp.enabled": true })).expect("the settings can be written");
    let mut command = rustide_cli();
    command.arg("mcp").env(CONTAINER_CLIENT_VARIABLE, engine.path()).env("PATH", folder.path());
    command.env("XDG_CONFIG_HOME", folder.path()).env("XDG_STATE_HOME", folder.path()).env("XDG_RUNTIME_DIR", folder.path());
    command.env("RUSTIDE_DOTNET", NO_PROGRAM);
    let mut process = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("the program can be started");
    let mut input = process.stdin.take().expect("the input is a pipe");
    let show = tool_call(2, "command_view_containers", &json!({}));
    let deadline = Instant::now() + WAIT_LIMIT;

    // Act
    input.write_all(format!("{INITIALIZE}\n{show}\n").as_bytes()).expect("the program reads");
    while Instant::now() < deadline && engine.calls().is_ok_and(|calls| calls.is_empty()) {
        thread::park_timeout(Duration::from_millis(20));
    }
    drop(input);
    let ended = process.wait_with_output().expect("the program ends");

    // Assert
    let runs = engine.argument_lists().expect("the runs of the fake client can be read");
    assert!(ended.status.success(), "{:?}", ended.status);
    assert_eq!(runs.first().and_then(|arguments| arguments.get(..2)), Some(&["container".to_owned(), "ls".to_owned()][..]), "runs: {runs:?}");
}
