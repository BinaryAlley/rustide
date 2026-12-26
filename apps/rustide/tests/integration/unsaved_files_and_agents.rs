//! Integration tests for what an agent reads when a person runs tests and a file outside the agent's folders cannot be saved first
//! (specs/shell/file-commands.md, FILECMD-053; specs/test/test-explorer.md, TESTEXP-032), against a real workbench whose hosts a program plays.

use std::{fs, io, path::Path};

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::Value;

use crate::{
    test_explorer_shell::{RUN, TestsShell, usual_run},
    tests_and_agents::document_at,
};

/// What an agent reads in place of the name of a file outside its folders.
const NOT_SAVED: &str = "A file could not be saved.";

/// Returns the state `state` as an agent reads it that was given no folders.
fn read_by_an_agent(shell: &TestsShell, state: &str) -> Value {
    shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |reader| StateRegistry::read(reader, state))).unwrap_or_default()
}

/// Returns the states in which an agent reads `text`.
fn states_telling_an_agent(shell: &TestsShell, text: &str) -> Vec<&'static str> {
    let states = shell.context.read(StateRegistry::states);
    states.into_iter().map(|(id, _)| id).filter(|id| read_by_an_agent(shell, id).to_string().contains(text)).collect()
}

/// Keeps the file at `path` from being written, or lets it be written again.
///
/// # Errors
///
/// Returns why that was not possible.
fn protect(path: &Path, is_protected: bool) -> io::Result<()> {
    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_readonly(is_protected);
    fs::set_permissions(path, permissions)
}

/// Covers FILECMD-053 with TESTEXP-032: a person runs all tests, and a changed file cannot be saved. The person reads which; an agent reads it only of a file
/// in its folders, and of another one in no state that did not have it before, where the open documents are.
#[test]
fn run_all_when_a_file_cannot_be_saved_for_a_person_should_name_it_only_to_an_agent_that_may_use_it() {
    for is_outside in [false, true] {
        // Arrange
        let shell = TestsShell::open(&usual_run()).expect("the solution opens and its tests are found");
        shell.switch_on(&[]);
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let solution_folder = shell.files.solution().parent().expect("a file is in a folder").to_path_buf();
        let path = if is_outside { folder.path().join("Zanzibar.cs") } else { solution_folder.join("Zanzibar.cs") };
        fs::write(&path, "class Quay { }\n").expect("the folder is writable");
        shell.run("file.open-file", &[("path", &path.to_string_lossy())]);
        shell.settle();
        let edited = shell.run("editor.insert-text", &[("text", "changed ")]);
        shell.settle();
        let is_changed = document_at(&shell, &path);
        protect(&path, true).expect("the file can be protected");
        let before = states_telling_an_agent(&shell, "Zanzibar");

        // Act
        let outcome = shell.run("test.run-all", &[]);

        // Assert
        let has_ended = shell.wait_until(|waiting| waiting.is_running() == Some(false) && waiting.state(RUN).to_string().contains("buildFailed"));
        shell.settle();
        let after = states_telling_an_agent(&shell, "Zanzibar");
        let of_the_agent = ["shell.status-bar", "build.status", RUN].map(|state| read_by_an_agent(&shell, state).to_string());
        protect(&path, false).expect("the file can be written again");
        let case = format!("outside: {is_outside}, {outcome:?}");
        assert_eq!((edited, is_changed), (CommandOutcome::Completed, Some(true)), "{case}: the document has no change to save");
        assert!(has_ended, "{case}: the run goes on: {}", shell.state(RUN));
        assert!(shell.state("build.status")["current"]["reason"].to_string().contains("Zanzibar"), "{case}: the person does not read which file");
        assert!(!shell.started_hosts().iter().any(|note| note == "test run"), "{case}: tests ran");
        let new: Vec<&str> = after.into_iter().filter(|state| !before.contains(state)).collect();
        if is_outside {
            assert_eq!(new, Vec::<&str>::new(), "{case}: {of_the_agent:?}");
            assert!(of_the_agent[1].contains(NOT_SAVED), "{case}: {}", of_the_agent[1]);
        } else {
            assert!(new.contains(&"build.status"), "{case}: {new:?}");
        }
    }
}
