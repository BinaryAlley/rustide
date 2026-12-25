//! Behavior tests for reading a withheld output through the connection of an agent while the permission is switched on and off (DEBUGRUN-082, OUTPUT-063,
//! MCPOPTIONS-044): reading is held to the same as a command, also when another Rustide or the user changes the settings file.

use rustide_automation::{AutomationRequest, AutomationResponse};
use rustide_user_interface::{OutputService, READ_PROGRAM_OUTPUT};
use rustide_workspace::OutputEntry;
use serde_json::json;

use crate::mcp_shell::{Agent, McpShell, settings_with};

/// What the withheld output holds. It is nowhere else.
const SECRET: &str = "token7413";

/// The setting of the permission Read Program Output.
const SETTING: &str = "mcp.allow-read-program-contents";

/// Starts the app with the permission Read Program Output on, and with an output that needs it and holds [`SECRET`].
///
/// # Errors
///
/// Returns why the app could not be started, or that the output is there already.
fn shell_with_output() -> Result<McpShell, String> {
    let shell = McpShell::new(&settings_with(&[READ_PROGRAM_OUTPUT.name]))?;
    let output = shell.context.update(|app| OutputService::register_sensitive(app, "Private", &READ_PROGRAM_OUTPUT)).map_err(str::to_owned)?;
    output.append([OutputEntry { text: SECRET.to_owned(), project_number: None, message: None }]);
    shell.settle();
    shell.run("output.select-source", &[("name", "Private")]);
    shell.settle();
    Ok(shell)
}

/// Returns the state of the output as `agent` reads it, or an empty text when it gets none.
fn output_as_read_by(shell: &McpShell, agent: &Agent) -> String {
    match shell.ask(agent, AutomationRequest::ReadState { state: "output.text".to_owned(), start: None, count: None }) {
        Ok(AutomationResponse::State { value, .. }) => value.to_string(),
        Ok(_) | Err(_) => String::new(),
    }
}

/// Covers DEBUGRUN-082 with MCPOPTIONS-044: the user has switched the permission off in another Rustide, which has written it to the settings file. The next
/// thing that an agent does here is to read the state of the output, and it does not get the text. This is done several times, because Rustide also watches the
/// file and can notice the change by itself just before the agent reads.
///
/// What is wrong: the settings file is looked into before a command only, so an agent that reads first gets the text.
#[test]
fn read_state_when_the_permission_was_switched_off_in_the_file_should_withhold_the_text() {
    // Arrange
    let shell = shell_with_output().expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");
    let mut leaks = Vec::new();

    for round in 0..40 {
        let before = output_as_read_by(&shell, &agent);

        // Act
        shell.home.edit(&json!({ SETTING: false })).expect("the settings file can be written");
        let after = output_as_read_by(&shell, &agent);

        // Assert
        assert!(before.contains(SECRET), "round {round}: with the permission the agent does not read the text: {before}");
        if after.contains(SECRET) {
            leaks.push(round);
        }
        assert!(shell.wait_until(|waiting| waiting.permissions_on().is_empty()), "round {round}: the file is not followed");
        shell.switch(SETTING, true);
        shell.settle();
    }
    assert!(leaks.is_empty(), "the agent still reads the text after the permission was switched off, in the rounds {leaks:?}");
}
/// Covers DEBUGRUN-082 for the moment when the user switches the permission off and on in this Rustide: from the next read on the text is withheld, and the
/// permission is named, and with it the agent reads the text again.
#[test]
fn read_state_when_the_user_switches_the_permission_here_should_follow_at_once() {
    // Arrange
    let shell = shell_with_output().expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");

    // Act
    shell.switch(SETTING, false);
    let while_off = output_as_read_by(&shell, &agent);
    shell.switch(SETTING, true);
    let while_on = output_as_read_by(&shell, &agent);

    // Assert
    assert!(!while_off.contains(SECRET) && while_off.contains(READ_PROGRAM_OUTPUT.name), "{while_off}");
    assert!(while_on.contains(SECRET), "{while_on}");
}
