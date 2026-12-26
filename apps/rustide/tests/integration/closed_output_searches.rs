//! Behavior tests for what an agent learns from the search of an output with messages about files in closed folders (OUTPUT-063 with FINDFILES-064 and
//! MCPOPTIONS-054). A person searches, and the agent reads what was found.

use std::error::Error;

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin};
use rustide_user_interface::{ClosedFolder, ClosedFolders, CommandDispatcher, OutputService, StateRegistry};
use rustide_workspace::{FilePlace, OutputEntry, OutputMessage, Severity};
use serde_json::Value;
use tempfile::TempDir;

use crate::edit_shell::EditShell;

/// The word that is looked for, which every line has.
const SOUGHT: &str = "cart";

/// The word in the line about the file in the closed folder.
const CLOSED_WORD: &str = "secret-8812";

/// The word in the line about the ordinary file.
const OPEN_WORD: &str = "open-3301";

/// The states with what the search has found.
const RESULTS: [&str; 2] = ["find-in-files.results", "find-in-files.results-window"];

/// Runs `work` as an agent without a permission.
fn as_an_agent<T>(shell: &EditShell, work: impl FnOnce(&mut App) -> T) -> T {
    shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), work))
}

/// Opens the workbench and lets a person list, with Find All, every line of an output that has a message about a file in the closed folder `folder/closed` and
/// one about an ordinary file.
///
/// # Errors
///
/// Returns what could not be set up.
fn shell_with_a_searched_output(folder: &TempDir) -> Result<EditShell, Box<dyn Error>> {
    let mut shell = EditShell::new()?;
    shell.open("Shop.txt", "a shop\n")?;
    let output = shell.context.update(|app| {
        ClosedFolders::close(app, ClosedFolder::new(folder.path().join("closed"), "This did not run. The folder is closed."));
        OutputService::register(app, "Example")
    })?;
    let message = |name: &str, word: &str| {
        let place = FilePlace { path: folder.path().join(name), line: 1, column: None };
        let message = Some(OutputMessage { severity: Severity::Error, place: Some(place) });
        OutputEntry { text: format!("{SOUGHT} {word}"), project_number: None, message }
    };
    output.append([message("closed/a.txt", CLOSED_WORD), message("b.txt", OPEN_WORD)]);
    shell.settle();
    shell.run("view.output", &[]);
    shell.settle();
    shell.press("ctrl-f");
    shell.settle();
    shell.run("quick-find.set-choice", &[("choice", "text"), ("value", SOUGHT)]);
    shell.settle();
    shell.run("quick-find.find-all", &[]);
    shell.settle();
    Ok(shell)
}

/// Covers OUTPUT-063 and FINDFILES-064: the results have the line about the closed file for a person only. The agent reads the other line.
#[test]
fn results_when_an_output_has_a_line_about_a_closed_file_should_withhold_that_line_from_an_agent() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");

    // Act
    let shell = shell_with_a_searched_output(&folder).expect("the workbench opens");

    // Assert
    for state in RESULTS {
        let of_the_person = shell.state(state).to_string();
        let of_the_agent = as_an_agent(&shell, |app| StateRegistry::read(app, state)).unwrap_or_default().to_string();
        assert!([CLOSED_WORD, OPEN_WORD].iter().all(|word| of_the_person.contains(word)), "{state}: a person reads both lines: {of_the_person}");
        assert!(of_the_agent.contains(OPEN_WORD), "{state}: the other line is told: {of_the_agent}");
        assert!(!of_the_agent.contains(CLOSED_WORD), "{state}: {of_the_agent}");
    }
}

/// Covers OUTPUT-063 and FINDFILES-062: an agent does not get the line by copying the result that a person has selected.
#[test]
fn copy_when_the_result_is_a_line_about_a_closed_file_should_not_give_it_to_an_agent() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let shell = shell_with_a_searched_output(&folder).expect("the workbench opens");
    let results = shell.state("find-in-files.results");
    let id = results.pointer("/results/0/id").map(|number| number.as_str().map_or_else(|| number.to_string(), str::to_owned)).expect("there is a result");
    shell.run("find-in-files.go-to-result", &[("result", &id), ("onlySelect", "true")]);
    shell.copy_to_clipboard("copied before");

    // Act
    as_an_agent(&shell, |app| CommandDispatcher::run(CommandId::new("find-in-files.copy"), &CommandArguments::default(), app));
    shell.settle();
    let after_the_agent = shell.clipboard().unwrap_or_default();
    shell.run("find-in-files.copy", &[]);

    // Assert
    assert_eq!(results.pointer("/results").and_then(Value::as_array).map(Vec::len), Some(2), "{results}");
    assert!(!after_the_agent.contains(CLOSED_WORD), "{after_the_agent}");
    assert!(shell.clipboard().is_some_and(|copied| copied.contains(CLOSED_WORD)), "a person copies it");
}
