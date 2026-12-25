//! Integration tests for what an agent is told of the lines that a person found in a folder that is closed to agents (MCPOPTIONS-054).

use gpui::App;
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::Value;

use crate::{
    agents::run_as_agent,
    find_shell::{FIND_ALL, FindShell, GO_TO_RESULT, RESULTS, found_files, ids, items},
    window_shell::{RESULTS_WINDOW, WINDOW, WindowShell},
};

/// A word in the file that is closed to agents.
const CLOSED_WORD: &str = "secret-8812";

/// A word in the ordinary file.
const OPEN_WORD: &str = "open-3301";

/// Returns a solution with an ordinary file and one in Git's own data folder, which a link with an ordinary name leads to. Both say `Total`.
fn shop_with_a_closed_file() -> SolutionOnDisk {
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/.git/description", format!("Total {CLOSED_WORD}\n"));
    files.write("Shop/App/Cart.cs", format!("Total {OPEN_WORD}\n"));
    files.link_folder("Shop/App/Data", "Shop/App/.git");
    files.add_project("App", &["Shop/App/Cart.cs", "Shop/App/Data/description"]);
    files
}

/// Returns the names of the states in which an agent reads `word`.
fn states_with(shell: &FindShell, word: &str) -> Vec<&'static str> {
    let names: Vec<&str> = shell.context.read(|app| StateRegistry::states(app).into_iter().map(|(id, _)| id).collect());
    names.into_iter().filter(|name| state_for_an_agent(shell, name).to_string().contains(word)).collect()
}

/// Returns the value of the state `state` as an agent reads it.
fn state_for_an_agent(shell: &FindShell, state: &str) -> Value {
    let read = |agent_app: &mut App| StateRegistry::read(agent_app, state);
    shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), read)).unwrap_or_default()
}

/// Covers MCPOPTIONS-054: an agent reads where a person found something in a closed folder, but not the line, in no state. Of an ordinary file it reads the
/// line.
#[test]
fn results_when_a_person_found_something_in_a_closed_folder_should_keep_the_line_from_an_agent() {
    // Arrange
    let files = shop_with_a_closed_file();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");

    // Act
    let found = windows.shell.find("Total", &[]);
    let _window = windows.open_find_window();
    windows.show_results(1);
    windows.shell.settle();

    // Assert
    let told = state_for_an_agent(&windows.shell, RESULTS);
    let is_told = |item: &Value| (item["text"].is_string(), item["highlights"].is_array(), item.get("withheld").is_some_and(Value::is_string));
    assert_eq!(found_files(&found), ["Cart.cs", "description"]);
    assert!(found.to_string().contains(CLOSED_WORD), "a person reads it: {found}");
    assert_eq!(items(&told).iter().map(is_told).collect::<Vec<_>>(), [(true, true, false), (false, false, true)], "{told}");
    assert_eq!(states_with(&windows.shell, CLOSED_WORD), Vec::<&str>::new());
    assert!(windows.shell.state(RESULTS_WINDOW).to_string().contains(CLOSED_WORD), "the window shows the line to a person");
    let in_the_window = state_for_an_agent(&windows.shell, RESULTS_WINDOW).to_string();
    assert!(in_the_window.contains(OPEN_WORD) && in_the_window.contains("withheld"), "{in_the_window}");
}

/// Covers FINDFILES-064 with MCPOPTIONS-054: the window begins with the text that a person selected in a closed file, and no state tells it to an agent, also
/// after they searched for it. One that was selected in an ordinary file is told.
#[test]
fn find_in_files_when_the_text_was_selected_in_a_closed_file_should_keep_it_from_an_agent() {
    for (name, word, is_told) in [("Shop/App/.git/description", CLOSED_WORD, false), ("Shop/App/Cart.cs", OPEN_WORD, true)] {
        // Arrange
        let files = shop_with_a_closed_file();
        let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
        windows.shell.open(&files.path(name));
        let (start, end) = ("Total ".len(), "Total ".len() + word.len());
        windows.shell.run("editor.set-selection", &[("anchor", &start.to_string()), ("head", &end.to_string())]);

        // Act
        let _window = windows.open_find_window();
        let when_it_opened = (windows.find_window("text"), states_with(&windows.shell, word));
        windows.shell.run(FIND_ALL, &[]);

        // Assert
        assert_eq!(when_it_opened.0, word);
        assert_eq!(when_it_opened.1.contains(&WINDOW), is_told, "{:?}", when_it_opened.1);
        assert_eq!(when_it_opened.1.is_empty(), !is_told, "{:?}", when_it_opened.1);
        assert_eq!(states_with(&windows.shell, word).is_empty(), !is_told, "{:?}", states_with(&windows.shell, word));
    }
}

/// Covers MCPOPTIONS-054: an agent cannot copy the line of a result in a closed folder, which the person selected. That of an ordinary file it can.
#[test]
fn copy_when_the_result_is_in_a_closed_folder_should_refuse_an_agent() {
    // Arrange
    let files = shop_with_a_closed_file();
    let shell = WindowShell::new(Some(&files)).expect("the shell can be set up").shell;
    let found = shell.find("Total", &[]);

    for (id, word) in ids(&found).iter().zip([OPEN_WORD, CLOSED_WORD]) {
        shell.run(GO_TO_RESULT, &[("result", id), ("onlySelect", "true")]);

        // Act
        let copied = run_as_agent(&shell, "find-in-files.copy", &[]);

        // Assert
        assert_eq!(copied == CommandOutcome::Completed, word == OPEN_WORD, "{word}: {copied:?}");
        let clipboard = shell.context.read(|app| app.read_from_clipboard().and_then(|item| item.text())).unwrap_or_default();
        assert!(clipboard.contains(OPEN_WORD) && !clipboard.contains(CLOSED_WORD), "{word}: {clipboard}");
    }
}
