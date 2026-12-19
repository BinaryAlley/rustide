//! Integration tests for agents that name folders to search (FINDFILES-064, FINDFILES-076 and AGENTS.md rule 63).

use rustide_commands::{AgentConnectionId, CommandOutcome};
use rustide_user_interface::{AgentFolders, FolderPlace};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    agents::{run_as_agent, start_as},
    find_shell::{FIND_ALL, FIND_NEXT, FindShell, REFRESH, SEARCH, found_files, items, refusal, shop, value_at},
    folders::{CHOOSE_FOLDERS, look_in},
    replace_shell::{BEFORE, REPLACE_ALL, on_disk},
    window_shell::WindowShell,
};

/// What an agent is told that names a folder outside its own (FINDFILES-064).
const FOLDER_REFUSAL: &str = "This did not run. AI agents cannot search that folder.";

/// Covers FINDFILES-064 and FINDFILES-076: an agent names folders below that of the solution. They are for its search only: neither the choice nor the list
/// of the user changes.
#[test]
fn find_all_when_an_agent_names_folders_of_the_solution_should_search_them_for_it_alone() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.find("one", &[("lookIn", &look_in(&files, &["Shop/docs"]))]);
    let choices = shell.state(SEARCH);

    // Act
    let outcome = run_as_agent(&shell, FIND_ALL, &[("text", "Total"), ("lookIn", &look_in(&files, &["Shop/Library", "Shop/App/Models"]))]);

    // Assert
    let results = shell.results();
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(found_files(&results), ["Item.cs", "Open.txt", "Price.cs"], "{results}");
    assert_eq!(shell.state(SEARCH), choices);
}

/// Covers FINDFILES-064, FINDFILES-076 and AGENTS.md rule 63: with one folder outside, nothing is searched, opened or said about what is there. The answer
/// does not tell a folder that exists from one that does not, and what the person found stays.
#[test]
fn find_all_when_an_agent_names_a_folder_outside_should_search_nothing() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.find("Total", &[]);
    let before = (shell.results(), shell.state(SEARCH)["lookIn"].clone());
    let mut cases = vec![
        ("outside", look_in(&files, &["Outside"])),
        ("outside and not there", look_in(&files, &["Outside/Nowhere"])),
        ("the second one", look_in(&files, &["Shop/App", "Outside"])),
        ("the first one", look_in(&files, &["Outside", "Shop/App"])),
        ("by a way through its own", look_in(&files, &["Shop/App/../../Outside"])),
        ("another that begins alike", look_in(&files, &["Shop2"])),
    ];
    if cfg!(windows) {
        cases.push(("on another computer", r"\\computer.invalid\share".to_owned()));
        cases.push(("on another computer, with one of its own", format!(r"{};\\computer.invalid\share", look_in(&files, &["Shop/App"]))));
    }

    for (case, folders) in cases {
        for command in [FIND_ALL, FIND_NEXT] {
            // Act
            let outcome = run_as_agent(&shell, command, &[("text", "Total"), ("lookIn", &folders)]);

            // Assert
            assert_eq!(refusal(&outcome), Some(FOLDER_REFUSAL), "{case}, {command}: {outcome:?}");
            assert_eq!((shell.results(), shell.state(SEARCH)["lookIn"].clone()), before, "{case}, {command}");
            assert_eq!(shell.active_document(), Value::Null, "{case}, {command}");
        }
    }
}

/// Covers FINDFILES-064 and FINDFILES-076: a folder whose name is a link that leads outside is not searched either, and neither are the others then. The
/// refusal may come at once or end the search, which then says nothing about the files there.
#[test]
fn find_all_when_an_agent_names_a_link_that_leads_outside_should_find_nothing() {
    // Arrange
    let files = shop();
    files.link_folder("Shop/App/Link", "Outside");
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let folders = look_in(&files, &["Shop/Library", "Shop/App/Link"]);
    let for_a_person = shell.find("Total", &[("lookIn", &folders)]);

    // Act
    let outcome = run_as_agent(&shell, FIND_ALL, &[("text", "Total"), ("lookIn", &folders)]);

    // Assert
    let results = shell.results();
    assert_eq!(found_files(&for_a_person), ["Loose.txt", "Open.txt", "Price.cs", "Shared.cs"], "{for_a_person}");
    if refusal(&outcome) != Some(FOLDER_REFUSAL) {
        assert_eq!((value_at(&results, "/search/status"), shell.status()), (&json!("stopped"), FOLDER_REFUSAL.to_owned()), "{outcome:?}");
        assert!(items(&results).is_empty(), "{results}");
        assert_eq!(results["counts"], json!({ "matchingLines": 0, "matchingFiles": 0, "searchedFiles": 0, "unreadFiles": 0 }));
    }
}

/// Covers FINDFILES-064, FINDFILES-076 and MCPOPTIONS-059: an agent that was given a folder outside names it, and another agent cannot.
#[test]
fn find_all_when_an_agent_was_given_the_folder_should_search_it() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let [with_folder, without] = [1, 2].map(AgentConnectionId::new);
    let place = FolderPlace::new(files.path("Outside")).follow();
    shell.context.update(|app| AgentFolders::give(app, with_folder, vec![place]));
    let folders = look_in(&files, &["Outside", "Shop/Library"]);

    for (connection, expected) in [(with_folder, None), (without, Some(FOLDER_REFUSAL))] {
        // Act
        let outcome = start_as(&shell, Some(connection), FIND_ALL, &[("text", "Total"), ("lookIn", &folders)]);
        shell.settle();

        // Assert
        assert_eq!(refusal(&outcome), expected, "{outcome:?}");
        assert_eq!(found_files(&shell.results()), ["Loose.txt", "Open.txt", "Price.cs", "Shared.cs"]);
    }
}

/// Covers FINDFILES-064 and FINDFILES-076: the folders that the user chose do not open them to an agent, neither when it leaves out the place nor when it runs
/// the user's search again.
#[test]
fn find_all_when_the_user_chose_folders_outside_should_still_refuse_an_agent() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let found = shell.find("Total", &[("lookIn", &look_in(&files, &["Shop/App", "Outside"]))]);

    for (command, arguments) in [(FIND_ALL, &[("text", "Total")][..]), (REFRESH, &[])] {
        // Act
        let outcome = run_as_agent(&shell, command, arguments);

        // Assert
        assert_eq!(refusal(&outcome), Some(FOLDER_REFUSAL), "{command}: {outcome:?}");
        assert_eq!(shell.results(), found, "{command}");
    }
}

/// Covers FINDFILES-059 and FINDFILES-076: folders have closed files, so an agent needs the permission to replace there, and nothing is replaced without it.
#[test]
fn replace_all_when_an_agent_names_folders_should_need_the_permission() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", BEFORE);
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let folders = look_in(&files, &["Shop/App"]);

    // Act
    let outcome = run_as_agent(&shell, REPLACE_ALL, &[("text", "Total"), ("newText", "Sum"), ("lookIn", &folders)]);

    // Assert
    assert!(refusal(&outcome).is_some_and(|message| message.contains("Change Closed Files")), "{outcome:?}");
    assert_eq!((on_disk(&files.path("Shop/App/Cart.cs")), shell.results()["search"].clone()), (BEFORE.to_owned(), Value::Null));
    shell.replace("Total", "Sum", &[("lookIn", &folders)]);
    assert_eq!(on_disk(&files.path("Shop/App/Cart.cs")), "one Sum here\n", "a person needs none");
}

/// Covers FINDFILES-076: the dialog is for the user only, so an agent cannot open it.
#[test]
fn choose_folders_when_an_agent_runs_it_should_open_no_dialog() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");

    // Act
    let outcome = run_as_agent(&windows.shell, CHOOSE_FOLDERS, &[]);

    // Assert
    assert!(refusal(&outcome).is_some(), "{outcome:?}");
    assert!(!windows.shell.context.did_prompt_for_paths());
    assert_eq!(windows.shell.state(SEARCH)["lookIn"], json!("entire-solution"));
    windows.shell.run(CHOOSE_FOLDERS, &[]);
    assert!(windows.shell.context.did_prompt_for_paths(), "a person gets the dialog");
}
