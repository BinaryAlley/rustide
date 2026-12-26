//! Behavior tests of a desktop Rustide that is started with a solution whose build files an agent has written before (specs/options/mcp-page.md,
//! MCPOPTIONS-067).

use std::{thread, time::Duration};

use rustide_commands::CommandOrigin;
use rustide_text::TextEncoding;
use rustide_user_interface::{
    CommandDispatcher, OpenSolutionSaves,
    fixtures::{expect_other_threads, switch_mcp},
};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::Value;

use crate::crash_shell::CrashShell;

/// How the status bar begins while Rustide waits for a person (MCPOPTIONS-065).
const WAITING: &str = "Rustide has not read the projects again, because an AI agent changed files that they are built from.";

/// The pause between two looks at the states.
const PAUSE: Duration = Duration::from_millis(10);

/// How often is looked, which takes far longer than anything here does.
const LOOK_COUNT: u32 = 3_000;

/// Waits until `shell` has a solution open or says that it waits for a person, and returns whether a solution is open. Nothing is returned when neither
/// happens.
fn has_opened(shell: &CrashShell) -> Option<bool> {
    for _ in 0..LOOK_COUNT {
        shell.context.run_until_parked();
        if !shell.state("workspace.solution").is_null() {
            return Some(true);
        }
        if shell.state("shell.status-bar").get("text").and_then(Value::as_str).is_some_and(|text| text.starts_with(WAITING)) {
            return Some(false);
        }
        thread::park_timeout(PAUSE);
    }
    None
}

/// Starts a Rustide without a solution, has Rustide itself open the one of `files` there, and returns what [`has_opened`] returns.
#[expect(clippy::expect_used, reason = "a desktop that does not start must fail the test that needs it")]
fn opened_by_rustide(files: &SolutionOnDisk) -> Option<bool> {
    let shell = CrashShell::start(files).expect("the desktop starts");
    expect_other_threads(&shell.context);
    shell.context.update(|app| shell.workbench.solution.update(app, |service, context| service.open(files.solution_path(), context)));
    has_opened(&shell)
}

/// Covers MCPOPTIONS-067, "A Rustide with a window that is started with a solution was started by a person, so that counts as a person's opening": it opens the
/// solution although an agent has written a build file, and ends the notes, which stop only what Rustide opens by itself.
#[test]
fn start_desktop_when_an_agent_wrote_a_build_file_before_should_open_the_solution_as_a_person_does() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.write("Shop/Shop.slnx", "<Solution />");
    let shell = CrashShell::start(&files).expect("the desktop starts");
    expect_other_threads(&shell.context);
    let saves = shell.context.update(|app| {
        switch_mcp(app, true);
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), OpenSolutionSaves::now)
    });
    let written = saves.write(&files.path("Shop/Directory.Build.props"), "<Project />\n", TextEncoding::Utf8).map_err(|error| error.to_string());
    shell.context.run_until_parked();
    drop((saves, shell));

    // Act
    let before = opened_by_rustide(&files);
    let started = CrashShell::start_with(&files, Some(files.solution_path())).expect("the desktop starts");
    expect_other_threads(&started.context);
    let at_the_start = has_opened(&started);
    drop(started);
    let afterwards = opened_by_rustide(&files);

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(at_the_start, Some(true), "a person has started Rustide with the solution");
    assert_eq!(before, Some(false), "Rustide itself waits before");
    assert_eq!(afterwards, Some(true), "the person has gone on");
}
