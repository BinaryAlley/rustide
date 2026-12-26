//! Integration tests for the solution that the command line of a session without a window names (specs/options/mcp-page.md, MCPOPTIONS-067).

use std::{thread, time::Duration};

use rustide_commands::CommandOrigin;
use rustide_text::TextEncoding;
use rustide_user_interface::{
    CommandDispatcher, OPEN_SOLUTIONS, OpenSolutionSaves, SolutionState, StatusMessage,
    fixtures::{expect_other_threads, switch_agent_permissions_on, switch_mcp},
};
use rustide_workspace::fixtures::SolutionOnDisk;

use crate::file_command_shell::FileCommandShell;

/// How the status bar begins while Rustide waits for a person (MCPOPTIONS-065).
const WAITING: &str = "Rustide has not read the projects again, because an AI agent changed files that they are built from.";

/// The pause between two looks.
const PAUSE: Duration = Duration::from_millis(10);

/// How often is looked, which takes far longer than anything here does.
const LOOK_COUNT: u32 = 3_000;

/// Starts a session with the solution of `files`, while Open Solutions is on for agents if `is_allowed`, and returns whether the solution is open once that is
/// decided. Nothing is returned when neither the solution opens nor Rustide says that it waits.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that needs it")]
fn has_opened(files: &SolutionOnDisk, is_allowed: bool) -> Option<bool> {
    let shell = FileCommandShell::new().expect("the shell can be set up");
    expect_other_threads(&shell.context);
    shell.context.update(|app| {
        SolutionState::start(app, Some(files.key_folder()));
        switch_mcp(app, true);
        if is_allowed {
            switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]);
        }
        shell.solution.update(app, |service, context| service.open_for_session(files.solution_path(), context));
    });
    for _ in 0..LOOK_COUNT {
        shell.context.run_until_parked();
        if shell.context.read(|app| shell.solution.read(app).session().is_some()) {
            return Some(true);
        }
        if shell.context.read(|app| StatusMessage::text(app).starts_with(WAITING)) {
            return Some(false);
        }
        thread::park_timeout(PAUSE);
    }
    None
}

/// Covers MCPOPTIONS-067, "What it does": the session opens the solution that an agent has written nothing for. After an agent has written a build file it
/// opens it only with Open Solutions, which does not end the notes.
#[test]
fn open_for_session_when_an_agent_wrote_a_build_file_should_open_the_solution_only_with_open_solutions() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.write("Shop/Shop.slnx", "<Solution />");
    let before = has_opened(&files, false);
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let saves = shell.context.update(|app| {
        SolutionState::start(app, Some(files.key_folder()));
        switch_mcp(app, true);
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), OpenSolutionSaves::now)
    });
    saves.write(&files.path("Shop/Directory.Build.props"), "<Project />\n", TextEncoding::Utf8).expect("the agent can write");
    drop((saves, shell));

    // Act
    let later = [false, true, false].map(|is_allowed| has_opened(&files, is_allowed));

    // Assert
    assert_eq!(before, Some(true), "nothing is in the way at first");
    assert_eq!(later, [Some(false), Some(true), Some(false)], "without, with and again without Open Solutions");
}
