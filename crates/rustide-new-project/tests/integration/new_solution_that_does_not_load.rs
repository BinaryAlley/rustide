//! Integration tests for a new solution that was created and cannot be loaded (specs/shell/new-project.md, NEWPROJ-101 and NEWPROJ-099).

use std::{
    fs, thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::{
    creation_shell::{CREATIONS, CreationShell, last_of, write_file},
    new_project_shell::succeeded,
};

/// The program that the shell of the tests starts as the host that reads solutions. It is not there, so no solution loads, and the reason names it.
const PROGRAM: &str = "this-program-does-not-exist-anywhere";

/// What Rustide says before the reason why a solution was not loaded.
const NOT_LOADED: &str = "could not be loaded";

/// How long a test waits for the solution file to be written.
const WAIT_LIMIT: Duration = Duration::from_secs(60);

/// Returns the message of `creation`.
fn message_of(creation: &Value) -> String {
    creation["message"].as_str().unwrap_or_default().to_owned()
}

/// Returns whether `message` says first that `Gate` was created and then why the solution was not loaded.
fn says_both(message: &str) -> bool {
    matches!((message.find("Gate was created"), message.find(NOT_LOADED)), (Some(success), Some(reason)) if success < reason)
}

/// Covers NEWPROJ-101: everything is on the disk, so the creation has succeeded. Its message, which the status bar goes on showing, says so and then why the
/// solution was not loaded.
#[test]
fn new_project_when_the_new_solution_cannot_be_loaded_should_say_that_it_was_created_and_why_not_loaded() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");

    // Act
    creation.begin_gate(false, true).expect("the creation starts");
    creation.creating_host().expect("the host is asked to create").create();
    let ended = creation.ended();

    // Assert
    let (message, status) = (message_of(&ended), creation.shell.status());
    assert_eq!(ended["result"], succeeded(), "{ended}");
    assert!(says_both(&message) && message.contains(PROGRAM), "{message}");
    assert_eq!(status, message, "the status bar says the same");
    assert!(creation.shell.files.path("Shop/New/River/Gate/Program.cs").exists());
}

/// Covers NEWPROJ-101: the solution file is damaged by another program before it is opened. The creation has succeeded all the same, nothing is taken away, and
/// the message has the reason.
#[test]
fn new_project_when_the_new_solution_file_is_damaged_before_it_opens_should_say_both() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let solution = creation.path("Shop/New/River/River.slnx");
    creation.begin_gate(false, true).expect("the creation starts");
    let mut host = creation.creating_host().expect("the host is asked to create");
    host.create();
    drop(host);
    let deadline = Instant::now() + WAIT_LIMIT;
    while Instant::now() < deadline && !fs::read_to_string(&solution).unwrap_or_default().contains("Gate.csproj") {
        if !creation.shell.take_steps(1) {
            thread::park_timeout(Duration::from_millis(5));
            creation.shell.context.executor().advance_clock(Duration::from_millis(5));
        }
    }

    // Act
    write_file(&solution, "<Solution");
    let ended = creation.ended();

    // Assert
    assert_eq!((&ended["result"], &ended["keptFileCount"]), (&succeeded(), &json!(0)), "{ended}");
    assert!(says_both(&message_of(&ended)), "{ended}");
    assert_eq!(creation.shell.status(), message_of(&ended));
    assert!(creation.shell.files.path("Shop/New/River/Gate/Program.cs").exists());
}

/// Covers NEWPROJ-099 and NEWPROJ-101: of a person's creation an agent reads that it has succeeded and that not everything could be done, but in no state the
/// reason. Of its own creation it reads that the solution was not loaded.
#[test]
fn creations_when_the_new_solution_cannot_be_loaded_should_tell_an_agent_the_reason_only_of_its_own() {
    for is_an_agents in [false, true] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");

        // Act
        creation.begin_gate(is_an_agents, true).expect("the creation starts");
        creation.creating_host().expect("the host is asked to create").create();
        creation.ended();
        let told = last_of(&creation.shell.state_for_an_agent(CREATIONS));

        // Assert
        let message = message_of(&told);
        assert_eq!((&told["result"], &told["name"]), (&succeeded(), &json!("Gate")), "an agent's: {is_an_agents}: {told}");
        assert_eq!(says_both(&message), is_an_agents, "an agent's: {is_an_agents}: {message}");
        if !is_an_agents {
            assert!(message.contains("Not everything"), "{message}");
            for state in [CREATIONS, "shell.status-bar"] {
                let read = creation.shell.state_for_an_agent(state).to_string();
                assert!(!read.contains(PROGRAM) && !read.contains(NOT_LOADED), "{state}: {read}");
            }
        }
    }
}
