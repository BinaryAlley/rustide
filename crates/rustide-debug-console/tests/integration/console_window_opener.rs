//! Integration tests of [`ConsoleWindowOpener`]. The console host is this test program itself, of which only
//! [`console_host_when_started_by_a_test_should_greet`] runs then. No window opens.

use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use rustide_debug_console::{CONSOLE_PIPE_VARIABLE, CONSOLE_SECRET_VARIABLE, ConsoleEvent, ConsoleWindowOpener};
use rustide_platform::{LocalConnection, hide_console_window};

/// How long the host waits for Rustide. It only guards against a test hanging.
const PATIENCE: Duration = Duration::from_secs(60);

/// Returns this test program, which stands for both files that an opener needs. If the system does not tell where it is, no file is there and the test fails.
fn this_program() -> PathBuf {
    env::current_exe().unwrap_or_default()
}

/// Turns `command`, which starts this program as the console host, into one that runs the test which acts as the host.
fn act_as_host(command: &mut Command) {
    let variables: Vec<(OsString, OsString)> = command.get_envs().filter_map(|(name, value)| value.map(|given| (name.to_owned(), given.to_owned()))).collect();
    let mut host = Command::new(command.get_program());
    host.args(["console_window_opener::console_host_when_started_by_a_test_should_greet", "--exact"]).envs(variables);
    host.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    hide_console_window(&mut host);
    *command = host;
}

/// Acts as the console host, when [`act_as_host`] has started this: greets, and stays until Rustide ends the connection.
#[test]
fn console_host_when_started_by_a_test_should_greet() {
    let (Some(pipe), Ok(secret)) = (env::var_os(CONSOLE_PIPE_VARIABLE), env::var(CONSOLE_SECRET_VARIABLE)) else { return };
    let mut connection = LocalConnection::open(Path::new(&pipe)).expect("Rustide listens");
    let greeting = format!("{{\"type\":\"hello\",\"version\":1,\"secret\":\"{secret}\"}}\n");
    connection.write_all(greeting.as_bytes(), PATIENCE).expect("Rustide takes a line");
    let mut piece = [0; 512];
    while connection.read(&mut piece, PATIENCE).is_ok_and(|count| count > 0) {}
}

/// Covers DEBUGRUN-140 and DEBUGRUN-144: the window is there once the host has greeted, with what the hook of its program needs, and the host goes with it.
#[test]
fn open_when_the_host_greets_should_return_the_window_with_the_variables_of_its_program() {
    // Arrange
    let opener = ConsoleWindowOpener::new(this_program(), this_program(), act_as_host);

    // Act
    let window = opener.open("Shop.exe").expect("the host greets");
    let first = window.events.recv_blocking();
    let environment = window.environment.clone();
    let events = window.events.clone();
    drop(window);
    while events.recv_blocking().is_ok() {}

    // Assert
    assert_eq!(first.ok(), Some(ConsoleEvent::HostGreeted));
    assert!(environment.get("DOTNET_STARTUP_HOOKS").is_some_and(|hooks| hooks.starts_with(&*this_program().to_string_lossy())), "{environment:?}");
    assert!(environment.contains_key(CONSOLE_PIPE_VARIABLE) && environment.contains_key("RUSTIDE_CONSOLE_PROCESS"));
}

/// Covers DEBUGRUN-145: each thing that can be missing or fail is said in other words, and none of them names a path.
#[test]
fn open_when_something_is_missing_or_fails_should_say_what() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let (missing, text) = (folder.path().join("missing"), folder.path().join("text.exe"));
    fs::write(&text, "no program").expect("the file can be written");
    // Unlike the real console host, this program does not know the arguments of one, and ends without a greeting.
    let silent = ConsoleWindowOpener::new(this_program(), this_program(), hide_console_window);
    let cases = [
        (ConsoleWindowOpener::new(missing.clone(), this_program(), hide_console_window), "the console host is not where"),
        (ConsoleWindowOpener::new(this_program(), missing, hide_console_window), "the startup hook is not where"),
        (ConsoleWindowOpener::new(text, this_program(), hide_console_window), "the console host could not be started"),
        (silent, "console host"),
    ];

    for (opener, expected) in cases {
        // Act
        let reason = opener.open("Shop.exe").map(|_| ()).expect_err("no window can be there");

        // Assert
        assert!(reason.contains(expected), "{reason}");
        let folder_name = folder.path().file_name().map(OsStr::to_string_lossy).expect("the folder has a name");
        assert!(!reason.contains(&*folder_name), "{reason}");
    }
}
