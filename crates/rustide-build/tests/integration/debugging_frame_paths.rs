//! Hostile-input tests for the paths that a debugger gives for the source of a frame (specs/debugger/running-and-stepping.md, DEBUGRUN-081 with
//! DEBUGRUN-044). The path is a word of another program: only an ordinary file on this computer is opened.
//!
//! These tests use the document editor of the fixture, which takes every path and never looks at the disk. So a path that is opened by mistake is seen as an
//! open document, while no device, pipe or other computer behind it is touched, also not by a run that fails. That nothing is asked about such a path cannot be
//! seen from here; the names of the other computers end in `.invalid`, which no network knows.

use std::fs;

use serde_json::{Value, json};

use crate::debugging_shell::{DebuggingShell, STEP_OVER};

/// The state that tells the next statement (DEBUGRUN-045).
const NEXT_STATEMENT: &str = "debug.next-statement";

/// The devices and pipes that a path can name whatever folder is open.
#[cfg(windows)]
const DEVICES: [&str; 7] = [
    r"\\.\NUL",
    "//./NUL",
    r"\\?\GLOBALROOT\Device\Null",
    r"\\.\COM1",
    r"\\.\pipe\rustide-test-that-nobody-serves",
    r"\\?\pipe\rustide-test-that-nobody-serves",
    r"\\.\PhysicalDrive99",
];

/// The devices that a path can name whatever folder is open.
#[cfg(not(windows))]
const DEVICES: [&str; 2] = ["/dev/null", "/dev/tty"];

/// The names that Windows keeps for devices in every folder.
#[cfg(windows)]
const RESERVED_NAMES: [&str; 6] = ["NUL", "nul", "CON", "COM1", "LPT1", "NUL.cs"];

/// No system but Windows keeps names for devices in every folder.
#[cfg(not(windows))]
const RESERVED_NAMES: [&str; 0] = [];

/// A file on another computer, in the spellings of one. No computer has a name that ends in `.invalid`.
const OTHER_COMPUTER: [&str; 10] = [
    r"\\build-server.invalid\share\Vault.cs",
    "//build-server.invalid/share/Vault.cs",
    r"\/build-server.invalid\share/Vault.cs",
    r"\\?\UNC\build-server.invalid\share\Vault.cs",
    r"\\?\unc\build-server.invalid\share\Vault.cs",
    "//?/UNC/build-server.invalid/share/Vault.cs",
    r"\\.\UNC\build-server.invalid\share\Vault.cs",
    r"\??\UNC\build-server.invalid\share\Vault.cs",
    "file://build-server.invalid/share/Vault.cs",
    "file:////build-server.invalid/share/Vault.cs",
];

/// Paths that depend on a folder or a drive that is current.
const RELATIVE: [&str; 3] = ["Vault.cs", "./Zeta/Vault.cs", "Zeta/Vault.cs"];

/// Paths that depend on the current drive, or on the current folder of a drive.
#[cfg(windows)]
const RELATIVE_TO_A_DRIVE: [&str; 2] = [r"\Vault.cs", "C:Vault.cs"];

/// No system but Windows has such paths.
#[cfg(not(windows))]
const RELATIVE_TO_A_DRIVE: [&str; 0] = [];

/// Returns a frame of the call stack as the protocol writes it, in the file that the debugger names `path`.
fn frame_in(path: &str) -> Value {
    let source = json!({"name": "Vault.cs", "path": path});
    json!({"id": 10, "name": "Vault.Total()", "line": 1, "column": 1, "endLine": 1, "endColumn": 9, "moduleId": "m", "source": source})
}

/// Returns the paths of the open documents, as the state `shell.documents` lists them.
fn open_documents(debugging: &DebuggingShell) -> Vec<String> {
    let documents = debugging.shell.state("shell.documents");
    let listed = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    listed.iter().filter_map(|document| document.get("path").and_then(Value::as_str).map(str::to_owned)).collect()
}

/// Pauses the program of a new session in the file that the debugger names `path`, and returns what is wrong with what Rustide does then, if anything is: a
/// document that was opened, no reason, a status bar that does not say it, a mark, or a session that is not paused. The files that a relative path could mean
/// are in the folder of the solution. Each path has a shell of its own, because two spellings can lead to the same document.
///
/// # Errors
///
/// Returns why the shell could not be set up, or that the program did not pause.
fn fault_at(path: &str) -> Result<Option<String>, String> {
    let debugging = DebuggingShell::new()?;
    for name in ["Vault.cs", "Zeta/Vault.cs"] {
        fs::write(debugging.shell.path_of(name), "class Vault;\n").map_err(|error| error.to_string())?;
    }
    debugging.fake_adapter.set_frames(vec![frame_in(path)]);
    debugging.start_paused()?;
    debugging.shell.wait_until_shown(|waiting| waiting.state(NEXT_STATEMENT).get("reason").is_some() || !open_documents(&debugging).is_empty());
    debugging.shell.settle();
    let statement = debugging.shell.state(NEXT_STATEMENT);
    let reason = statement.get("reason").and_then(Value::as_str).unwrap_or_default();
    let status_bar = debugging.shell.status_bar();
    let fault = if !open_documents(&debugging).is_empty() {
        Some("it was opened as a document".to_owned())
    } else if reason.is_empty() || statement.get("isMarked") == Some(&json!(true)) {
        Some(format!("the state of the next statement is {statement}"))
    } else if status_bar != reason {
        Some(format!("the status bar says {status_bar:?}, the state {reason:?}"))
    } else if debugging.session().get("state") != Some(&json!("paused")) {
        Some(format!("the session is {}", debugging.session()))
    } else {
        None
    };
    Ok(fault.map(|told| format!("{path}: {told}")))
}

/// Returns what is wrong with what Rustide does at a pause in each of `paths`, one entry for each path at which something is.
///
/// # Errors
///
/// Returns the error of [`fault_at`].
fn faults_at(paths: &[String]) -> Result<Vec<String>, String> {
    paths.iter().filter_map(|path| fault_at(path).transpose()).collect()
}

/// Covers DEBUGRUN-081 with DEBUGRUN-044: a path that names a device or a pipe, also by a name that is kept for a device in every folder, is no ordinary file.
/// Nothing is opened, the place counts as one without a source file, the status bar says so, and the session goes on.
///
/// What is wrong: every path that is absolute is opened.
#[test]
fn pause_when_the_debugger_names_a_device_or_a_pipe_should_open_nothing_and_say_so() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let in_folder = RESERVED_NAMES.iter().map(|name| folder.path().join(name).to_string_lossy().into_owned());
    let paths: Vec<String> = DEVICES.iter().map(|&path| path.to_owned()).chain(in_folder).collect();

    // Act
    let faults = faults_at(&paths).expect("the program pauses");

    // Assert
    assert!(faults.is_empty(), "{} of {} paths:\n{}", faults.len(), paths.len(), faults.join("\n"));
}

/// Covers DEBUGRUN-081 with DEBUGRUN-044: a folder is no file. Nothing is opened, the status bar says so, and the session goes on.
///
/// What is wrong: every path that is absolute is opened.
#[test]
fn pause_when_the_debugger_names_a_folder_should_open_nothing_and_say_so() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let named_like_a_file = folder.path().join("Folder.cs");
    fs::create_dir_all(&named_like_a_file).expect("the folder can be made");
    let paths = [folder.path().to_path_buf(), folder.path().join(""), named_like_a_file].map(|path| path.to_string_lossy().into_owned());

    // Act
    let faults = faults_at(&paths).expect("the program pauses");

    // Assert
    assert!(faults.is_empty(), "{} of {} paths:\n{}", faults.len(), paths.len(), faults.join("\n"));
}

/// Covers DEBUGRUN-081 with DEBUGRUN-044: a relative path says nothing about where the file is, so it is not looked up in any folder, also not when a file
/// with its name is there. Nothing is opened, the status bar says so, and the session goes on.
#[test]
fn pause_when_the_debugger_names_a_relative_path_should_open_nothing_and_say_so() {
    // Arrange
    let paths: Vec<String> = RELATIVE.iter().chain(&RELATIVE_TO_A_DRIVE).map(|&path| path.to_owned()).collect();

    // Act
    let faults = faults_at(&paths).expect("the program pauses");

    // Assert
    assert!(faults.is_empty(), "{} of {} paths:\n{}", faults.len(), paths.len(), faults.join("\n"));
}

/// Covers DEBUGRUN-081 with DEBUGRUN-044: a path on another computer is not opened in any of its spellings, for a program that a person debugs either: asking
/// for it alone would tell the other computer who the user is. The status bar says so and the session goes on.
///
/// What is wrong: every path that is absolute is opened.
#[test]
fn pause_when_the_debugger_names_a_file_on_another_computer_should_open_nothing_and_say_so() {
    // Arrange
    let paths = OTHER_COMPUTER.map(str::to_owned);

    // Act
    let faults = faults_at(&paths).expect("the program pauses");

    // Assert
    assert!(faults.is_empty(), "{} of {} paths:\n{}", faults.len(), paths.len(), faults.join("\n"));
}

/// Covers DEBUGRUN-081: an ordinary file on this computer is opened, also right after a pause at a path that is not, so one bad path does not end the
/// following of the program.
#[test]
fn pause_when_the_debugger_names_an_ordinary_file_after_a_bad_path_should_open_the_file() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let vault = debugging.shell.path_of("Vault.cs");
    fs::write(&vault, "class Vault;\n").expect("the source file can be written");
    debugging.fake_adapter.set_frames(vec![frame_in("Vault.cs")]);
    debugging.start_paused().expect("the program pauses");

    // Act
    debugging.fake_adapter.set_frames(vec![frame_in(&vault.to_string_lossy())]);
    debugging.shell.run(STEP_OVER);
    let has_paused = debugging.wait_for_pause(2);
    let has_opened = debugging.shell.wait_until_shown(|_| !open_documents(&debugging).is_empty());

    // Assert
    assert!(has_paused && has_opened, "the file is not open: {}", debugging.shell.state(NEXT_STATEMENT));
    assert_eq!(open_documents(&debugging), [vault.to_string_lossy()]);
}
