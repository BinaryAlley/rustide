//! Integration tests for agents that use Find in Files (FINDFILES-064) beside a person, told apart by the origin of the command.

use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace};
use rustide_workspace::fixtures::SolutionOnDisk;

use crate::{
    find_shell::{FIND_ALL, FindShell, GO_TO_RESULT, NEXT_RESULT, PREVIOUS_RESULT, REFRESH, SEARCH, file_name, found_files, ids, items, shop, value_at},
    window_shell::{KEEP_RESULTS, SEARCH_RESULTS, WindowShell},
};

/// Runs the command `id` with the arguments `pairs`, as an agent that was given no folder does, to its end.
pub(crate) fn run_as_agent(shell: &FindShell, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    run_as(shell, None, id, pairs)
}

/// Runs the command `id` with the arguments `pairs`, as the agent of `connection` does, to its end.
fn run_as(shell: &FindShell, connection: Option<AgentConnectionId>, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let outcome = start_as(shell, connection, id, pairs);
    shell.settle();
    outcome
}

/// Runs the command `id` with the arguments `pairs`, as the agent of `connection` does. What it starts in the background has not run yet.
pub(crate) fn start_as(shell: &FindShell, connection: Option<AgentConnectionId>, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    shell.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(connection), |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app))
    })
}

/// Returns the name of the file of the selected result, or an empty text when none is selected.
fn selected_file(shell: &FindShell) -> String {
    items(&shell.results()).iter().find(|item| item["isSelected"] == true).map_or_default(file_name)
}

/// Covers FINDFILES-064: the results of a person's search lead an agent only to files in its folder.
#[test]
fn next_result_when_an_agent_goes_on_should_skip_the_files_outside_its_folder() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let found = shell.find("Total", &[]);
    let names: Vec<String> = items(&found).iter().map(file_name).collect();
    let outside = names.iter().position(|name| name == "Shared.cs").expect("the file outside is found");
    let inside = |position: usize| names.get(position).cloned().unwrap_or_default();

    // Act
    let refused = run_as_agent(&shell, GO_TO_RESULT, &[("result", &ids(&found)[outside])]);
    let after_refusal = (selected_file(&shell), shell.active_document());
    let forward: Vec<String> = (0..names.len())
        .map(|_| {
            run_as_agent(&shell, NEXT_RESULT, &[]);
            selected_file(&shell)
        })
        .collect();
    let backward: Vec<String> = (0..names.len())
        .map(|_| {
            run_as_agent(&shell, PREVIOUS_RESULT, &[]);
            selected_file(&shell)
        })
        .collect();

    // Assert
    assert_eq!(outside, 0, "the file outside comes first: {names:?}");
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{refused:?}");
    assert_eq!(after_refusal, (String::new(), serde_json::Value::Null));
    let last = names.len() - 1;
    assert_eq!(forward, (1..=last).chain([1]).map(inside).collect::<Vec<_>>());
    assert_eq!(backward, (1..=last).rev().chain([last]).map(inside).collect::<Vec<_>>());
}

/// Covers FINDFILES-064: where every result is closed to the agent it goes nowhere, and what a person found stays as it is.
#[test]
fn next_result_when_every_result_is_outside_the_agents_folder_should_refuse() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&files.path("Outside/Shared.cs"));
    shell.find("Total", &[("lookIn", "current-document")]);

    for command in [NEXT_RESULT, PREVIOUS_RESULT] {
        // Act
        let outcome = run_as_agent(&shell, command, &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command}: {outcome:?}");
        assert_eq!(selected_file(&shell), "", "{command}");
    }
}

/// Covers FINDFILES-064: an agent's search reads only its folder, also when it runs a person's search again, and leaves the person's choices alone.
#[test]
fn find_all_when_an_agent_searches_should_leave_out_files_outside_its_folder_and_keep_no_choices() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.find("one", &[("matchCase", "true")]);
    let choices = shell.state(SEARCH);

    for (command, arguments) in [(FIND_ALL, &[("text", "Total"), ("matchCase", "false")][..]), (REFRESH, &[])] {
        // Act
        let outcome = run_as_agent(&shell, command, arguments);

        // Assert
        let results = shell.results();
        assert!(matches!(outcome, CommandOutcome::Started { .. }), "{command}: {outcome:?}");
        assert!(!found_files(&results).is_empty() && !found_files(&results).contains(&"Shared.cs".to_owned()), "{command}: {results}");
        assert_eq!(value_at(&results, "/counts/unreadFiles"), 1, "{command}");
        assert_eq!(shell.state(SEARCH), choices, "{command}");
    }
}

/// Covers FINDFILES-064, GITBASE-098 and MCPOPTIONS-054: Git's own data folder and the folder of Rustide's settings are closed to agents inside the solution's
/// folder too, also when a link with another name leads there. A person's search reads them.
#[test]
fn find_all_when_files_are_in_closed_folders_should_count_them_as_unread_for_an_agent_only() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    for file in ["Shop/App/Cart.cs", "Shop/App/.git/description", "Shop/App/.gitignore", "Shop/App/Choices/notes.txt", "Shop/App/Choices/deeper/more.txt"] {
        files.write(file, "Total\n");
    }
    files.link_folder("Shop/App/Data", "Shop/App/.git");
    files.link_folder("Shop/App/Wishes", "Shop/App/Choices/deeper");
    files.add_project(
        "App",
        &["Shop/App/Cart.cs", "Shop/App/Data/description", "Shop/App/.gitignore", "Shop/App/Choices/notes.txt", "Shop/App/Wishes/more.txt"],
    );
    let shell = FindShell::with_settings(Some(&files.path("Shop/App/Choices")), 0).expect("the shell can be set up");
    shell.open_solution(&files);
    let for_a_person = shell.find("Total", &[]);

    // Act
    let outcome = run_as_agent(&shell, FIND_ALL, &[("text", "Total"), ("lookIn", "entire-solution")]);

    // Assert
    let for_an_agent = shell.results();
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(found_files(&for_a_person), [".gitignore", "Cart.cs", "description", "more.txt", "notes.txt"], "{for_a_person}");
    assert_eq!(value_at(&for_a_person, "/counts/unreadFiles"), 0, "{for_a_person}");
    assert_eq!(found_files(&for_an_agent), [".gitignore", "Cart.cs"], "{for_an_agent}");
    assert_eq!(value_at(&for_an_agent, "/counts/unreadFiles"), 3, "{for_an_agent}");
}

/// Covers FINDFILES-064 and GITBASE-098: what a person found in Git's own data folder does not lead an agent there.
#[test]
fn go_to_result_when_the_file_is_in_a_closed_folder_should_refuse_an_agent_only() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/.git/description", "Total\n");
    files.write("Shop/App/Choices/notes.txt", "Total\n");
    files.link_folder("Shop/App/Data", "Shop/App/.git");
    files.add_project("App", &["Shop/App/Choices/notes.txt", "Shop/App/Data/description"]);
    let shell = FindShell::with_settings(Some(&files.path("Shop/App/Choices")), 0).expect("the shell can be set up");
    shell.open_solution(&files);
    let found = shell.find("Total", &[]);

    for (id, name) in ids(&found).iter().zip(["notes.txt", "description"]) {
        // Act
        let outcomes = [GO_TO_RESULT, NEXT_RESULT, PREVIOUS_RESULT].map(|command| {
            let arguments = [("result", id.as_str())];
            run_as_agent(&shell, command, if command == GO_TO_RESULT { &arguments } else { &[] })
        });

        // Assert
        assert!(outcomes.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{name}: {outcomes:?}");
        assert_eq!(shell.active_document(), serde_json::Value::Null, "{name} was opened for the agent");
    }
    assert_eq!(items(&found).iter().map(file_name).collect::<Vec<_>>(), ["notes.txt", "description"]);
    for id in ids(&found) {
        assert_eq!(shell.run(GO_TO_RESULT, &[("result", &id)]), CommandOutcome::Completed, "what limits the agent limits the person too");
    }
}

/// Covers FINDFILES-064 and MCPOPTIONS-059: each agent finds and reaches what is in the folders that it was given and in the solution's, whoever searched
/// before.
#[test]
fn find_all_when_two_agents_have_different_folders_should_search_for_each_only_its_own() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let names = ["Shop/App/Cart.cs", "First/One.cs", "First2/Alike.cs", "Second/Two.cs"];
    for name in names {
        files.write(name, "Total\n");
    }
    files.add_project("App", &names);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let agents = [(1, "First", "One.cs"), (2, "Second", "Two.cs")].map(|(number, folder, own)| (AgentConnectionId::new(number), folder, own));
    for (connection, folder, _) in agents {
        let place = FolderPlace::new(files.path(folder)).follow();
        shell.context.update(|app| AgentFolders::give(app, connection, vec![place]));
    }

    for (command, arguments) in [(FIND_ALL, &[("text", "Total"), ("lookIn", "entire-solution")][..]), (REFRESH, &[])] {
        for (connection, _, own) in agents {
            // Act
            let outcome = run_as(&shell, Some(connection), command, arguments);

            // Assert
            let results = shell.results();
            assert!(matches!(outcome, CommandOutcome::Started { .. }), "{command}: {outcome:?}");
            assert_eq!(found_files(&results), ["Cart.cs", own], "{command}: {results}");
            assert_eq!(value_at(&results, "/counts/unreadFiles"), 2, "{command}: {results}");
        }
    }
    let found = shell.find("Total", &[]);
    for (item, id) in items(&found).iter().zip(ids(&found)) {
        for (connection, _, own) in agents {
            let outcome = run_as(&shell, Some(connection), GO_TO_RESULT, &[("result", &id)]);
            let is_allowed = ["Cart.cs", own].contains(&file_name(item).as_str());
            assert_eq!(outcome == CommandOutcome::Completed, is_allowed, "{own}, {}: {outcome:?}", file_name(item));
        }
    }
    assert_eq!(found_files(&found).len(), names.len());
}

/// Covers FINDFILES-064, FINDFILES-070 and FINDFILES-071: an agent's file types hold for its search alone, and what it leaves out is as the user chose. An
/// open document outside its folder is not read for it, although the user's search finds it.
#[test]
fn find_all_when_an_agent_gives_file_types_should_keep_those_of_the_user() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&files.path("Outside/Loose.txt"));
    let for_the_user = shell.find("Total", &[("fileTypes", "*.txt"), ("includeMiscellaneousFiles", "true")]);
    let choices = shell.state(SEARCH);

    for (file_types, expected) in [(Some("*.md"), &["readme.md"][..]), (None, &["Open.txt"])] {
        // Act
        let arguments: Vec<(&str, &str)> = [("text", "Total")].into_iter().chain(file_types.map(|types| ("fileTypes", types))).collect();
        run_as_agent(&shell, FIND_ALL, &arguments);

        // Assert
        let results = shell.results();
        assert_eq!(found_files(&results), expected, "{file_types:?}: {results}");
        assert_eq!(value_at(&results, "/counts/unreadFiles"), u64::from(file_types.is_none()), "{file_types:?}");
        assert_eq!(shell.state(SEARCH), choices, "{file_types:?}");
    }
    assert_eq!(found_files(&for_the_user), ["Loose.txt", "Open.txt"]);
}

/// Covers FINDFILES-035, FINDFILES-064 and FINDFILES-072: an agent goes only to the results that are shown and in its folder.
#[test]
fn next_result_when_the_user_filtered_the_results_should_lead_an_agent_only_to_those_shown() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.find("Total", &[]);
    windows.shell.run(SEARCH_RESULTS, &[("text", ".cs")]);

    // Act
    let visited = [(); 4].map(|()| {
        run_as_agent(&windows.shell, NEXT_RESULT, &[]);
        selected_file(&windows.shell)
    });

    // Assert
    assert_eq!(visited, ["Cart.cs", "Item.cs", "Price.cs", "Cart.cs"]);
}

/// Covers FINDFILES-064 and FINDFILES-072: the state still has the results that the user's filters hide, so an agent can go to one of them.
#[test]
fn go_to_result_when_the_user_hid_the_result_should_take_an_agent_there() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let found = windows.shell.find("Total", &[]);
    let position = items(&found).iter().position(|item| file_name(item) == "Price.cs").expect("the file is found");
    windows.shell.run(SEARCH_RESULTS, &[("text", "Cart.cs")]);

    // Act
    let outcome = run_as_agent(&windows.shell, GO_TO_RESULT, &[("result", &ids(&found)[position])]);

    // Assert
    assert_eq!((outcome, file_name(&windows.shell.active_document())), (CommandOutcome::Completed, "Price.cs".to_owned()));
    assert_eq!(windows.shown(), ["Cart.cs:1"], "the filters of the user stay");
}

/// Covers FINDFILES-064 and FINDFILES-073: what the user keeps is not overwritten by an agent's search either.
#[test]
fn find_all_when_the_user_keeps_the_results_should_give_an_agent_another_window() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let kept = windows.shell.find("Total", &[]);
    windows.shell.run(KEEP_RESULTS, &[]);

    // Act
    run_as_agent(&windows.shell, FIND_ALL, &[("text", "one"), ("lookIn", "entire-solution")]);

    // Assert
    assert_eq!(windows.titles(), [("Find \"Total\"".to_owned(), true), ("Find \"one\"".to_owned(), false)]);
    windows.show_results(1);
    assert_eq!(windows.shell.results(), kept);
}
