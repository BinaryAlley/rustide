//! Behavior tests of the exit code of the real `rustide-cli`, which is what tells the program of an agent that its session did not start.

use std::{
    io,
    path::Path,
    process::{Output, Stdio},
};

use serde_json::json;

use crate::{mcp_switch::write_settings, rustide_cli_program::rustide_cli};

/// Runs `rustide-cli mcp`, with MCP switched on in the settings, with `arguments` and an input that ends at once, and waits until it has ended. What it keeps
/// for the user goes into `configuration_folder`.
///
/// # Errors
///
/// Returns why it could not be run.
fn run_session(arguments: &[&str], configuration_folder: &Path) -> io::Result<Output> {
    write_settings(configuration_folder, &json!({ "mcp.enabled": true }))?;
    let mut command = rustide_cli();
    command
        .arg("mcp")
        .args(arguments)
        .env("XDG_CONFIG_HOME", configuration_folder)
        .env("XDG_STATE_HOME", configuration_folder)
        .env("RUSTIDE_DOTNET", "this-program-does-not-exist-anywhere");
    command.stdin(Stdio::null()).output()
}

/// Covers MCPOPTIONS-059, "Whenever a session cannot start, the program ends with an exit code that says so", for a headless Rustide.
#[test]
fn main_when_an_allowed_folder_does_not_exist_should_fail_and_name_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let missing = folder.path().join("missing").display().to_string();

    // Act
    let ended = run_session(&["--allow", &missing], folder.path()).expect("the program runs");

    // Assert
    let message = String::from_utf8_lossy(&ended.stderr);
    assert!(ended.status.code().is_some_and(|code| code != 0), "status: {}, message: {message}", ended.status);
    assert!(message.contains(&missing), "message: {message}");
    assert_eq!(String::from_utf8_lossy(&ended.stdout), "", "the agent is answered nothing");
}

/// Covers the other side of the same sentence: a session that could start and whose input has ended did what it should.
#[test]
fn main_when_the_session_could_start_should_succeed() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let allowed = folder.path().display().to_string();

    // Act
    let ended = run_session(&["--allow", &allowed], folder.path()).expect("the program runs");

    // Assert
    assert!(ended.status.success(), "status: {}, message: {}", ended.status, String::from_utf8_lossy(&ended.stderr));
}
