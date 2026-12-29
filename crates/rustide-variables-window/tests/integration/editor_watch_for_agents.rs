//! Integration tests for the files from which an agent can take text with Add Watch of the editor (VARIABLES-134, MCPOPTIONS-054, MCPOPTIONS-059,
//! MCPOPTIONS-062).

use std::path::Path;

use rustide_commands::CommandOutcome;
use rustide_user_interface::{AgentFolders, FolderPlace, GIT_FOLDER_REFUSAL, OUTSIDE_REFUSAL, READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, RUN_PROGRAMS};
use rustide_workspace::fixtures::SolutionOnDisk;

use crate::{
    value_shell::{CART, ValueShell},
    variables_shell::{CONNECTION, VariablesShell, failure, plain},
    watch_shell::WATCH,
};

/// The command.
const ADD: &str = "editor.add-watch";

/// What an agent is told about Rustide's own files (MCPOPTIONS-054).
const SETTINGS_REFUSAL: &str = "This did not run. AI agents cannot change Rustide's own settings files.";

/// Pauses a program, and lets an agent connect that has the permissions called `permitted` and may use the folder of the solution.
///
/// # Errors
///
/// Returns what could not be set up.
fn with_agent(permitted: &[&str]) -> Result<ValueShell, String> {
    let paused = ValueShell::paused_with(vec![plain("count", "4", "int")])?;
    let folder = paused.files.path("Cart.cs").parent().map_or_default(Path::to_path_buf);
    paused.shell.connect_agent(permitted);
    paused.shell.context.update(|app| AgentFolders::give(app, CONNECTION, vec![FolderPlace::new(&folder).follow()]));
    paused.shell.context.run_until_parked();
    Ok(paused)
}

/// Opens the file at `path` as a person does.
fn open(shell: &VariablesShell, path: &Path) {
    assert_eq!(shell.run("file.open-file", &[("path", &path.to_string_lossy())]), CommandOutcome::Completed, "{}", path.display());
}

/// Selects what is between `anchor` and `head` as a person does.
fn select(shell: &VariablesShell, anchor: usize, head: usize) {
    let outcome = shell.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
    assert_eq!(outcome, CommandOutcome::Completed);
}

/// Covers VARIABLES-134, MCPOPTIONS-054, MCPOPTIONS-059 and MCPOPTIONS-062: an agent adds nothing from a document of a person that is outside its folders or in
/// a closed one, whatever is permitted. The refusal is that of the place, and the same whether text is selected, the caret is on a word, or there is none.
#[test]
fn add_watch_when_the_file_is_not_for_the_agent_should_add_nothing_and_tell_nothing_of_the_text() {
    // Arrange
    let paused = with_agent(&[READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name, READ_THE_CLIPBOARD.name]).expect("the program is paused");
    let shell = &paused.shell;
    let elsewhere = SolutionOnDisk::new();
    let places = [
        (elsewhere.write("Cart.cs", CART), OUTSIDE_REFUSAL),
        (elsewhere.write(".git/Cart.cs", CART), OUTSIDE_REFUSAL),
        (paused.files.write(".git/Cart.cs", CART), GIT_FOLDER_REFUSAL),
        (paused.files.write(".rt/Cart.cs", CART), SETTINGS_REFUSAL),
    ];
    let word = CART.find("Label").expect("the word is there");
    let brace = CART.find("{\n    void").expect("the brace is there");

    for (path, refusal) in places {
        open(shell, &path);
        for (case, anchor, head) in [("a selection", word, word + 3), ("a word", word, word), ("no word", brace, brace)] {
            select(shell, anchor, head);

            // Act
            let outcome = shell.run_for_agent(ADD, &[]);

            // Assert
            assert_eq!(failure(&outcome), refusal, "{}, {case}", path.display());
            assert_eq!(shell.names(WATCH), Vec::<String>::new(), "{}, {case}", path.display());
        }
    }
}

/// Covers VARIABLES-121 and VARIABLES-134: from a file in its folders an agent takes the text with Run Programs alone, and without that permission not even the
/// file is looked at.
#[test]
fn add_watch_when_the_file_is_for_the_agent_should_need_only_run_programs() {
    // Arrange
    let paused = with_agent(&[RUN_PROGRAMS.name]).expect("the program is paused");
    let shell = &paused.shell;
    let elsewhere = SolutionOnDisk::new();
    let word = CART.find("Label").expect("the word is there");
    select(shell, word, word);

    // Act
    shell.permit(&[READ_PROGRAM_OUTPUT.name, READ_THE_CLIPBOARD.name]);
    let without = shell.run_for_agent(ADD, &[]);
    open(shell, &elsewhere.write("Cart.cs", CART));
    let without_outside = shell.run_for_agent(ADD, &[]);
    let untouched = shell.names(WATCH);
    open(shell, &paused.cart());
    select(shell, word, word);
    shell.permit(&[RUN_PROGRAMS.name]);
    let with = shell.run_for_agent(ADD, &[]);
    shell.wait_until(|waiting| !waiting.names(WATCH).is_empty());

    // Assert
    assert!(failure(&without).contains(RUN_PROGRAMS.name) && without == without_outside, "{without:?}, {without_outside:?}");
    assert_eq!((untouched, failure(&with)), (Vec::new(), String::new()));
    assert_eq!(shell.names(WATCH), ["basket.Label"]);
}

/// Covers MCPOPTIONS-059: an agent that was given no folder, while no solution is open, takes text from no file.
#[test]
fn add_watch_when_the_agent_has_no_folder_should_be_refused() {
    // Arrange
    let paused = ValueShell::paused_with(vec![plain("count", "4", "int")]).expect("the program is paused");
    paused.shell.connect_agent(&[RUN_PROGRAMS.name]);
    let word = CART.find("Label").expect("the word is there");
    select(&paused.shell, word, word);

    // Act
    let outcome = paused.shell.run_for_agent(ADD, &[]);

    // Assert
    assert_eq!((failure(&outcome).as_str(), paused.shell.names(WATCH)), (OUTSIDE_REFUSAL, Vec::new()));
}
