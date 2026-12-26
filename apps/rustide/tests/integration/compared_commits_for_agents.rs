//! Integration tests for what an AI agent reads while two commits or two branches are compared, at the one place of Rustide that answers agents
//! (specs/editor/comparison.md: COMPARE-073 to COMPARE-075, COMPARE-101, COMPARE-102 and COMPARE-105; specs/options/mcp-page.md: MCPOPTIONS-054,
//! MCPOPTIONS-059 and MCPOPTIONS-062). The agents may use the solution's folder only, unless they were given another one.

use rustide_automation::{AutomationRequest, AutomationResponse, answer_request};
use rustide_commands::AgentConnectionId;
use rustide_user_interface::{AgentFolders, FolderPlace};
use serde_json::{Value, json};

use crate::{
    compared_commits_shell::{
        ALL, BASE, CLOSED, COMPARED, ComparedCommitsShell, DifferingFile, FILES, HERON, IBIS, JERBOA, OKAPI, OPEN, QUOKKA, TAPIR, WOMBAT, telling,
        telling_text, withheld,
    },
    comparison_for_agents::{ACTIVE, differences},
    comparison_ways_for_agents::has_run,
    editor_context_menu::read_state,
};

/// Returns how [`FILES`] lists all files for an agent to which those in `closed` are closed.
fn listed_without(closed: &[DifferingFile]) -> Value {
    ALL.iter().map(|file| if closed.contains(file) { withheld() } else { file.listed() }).collect()
}

/// Covers COMPARE-102, COMPARE-105 and MCPOPTIONS-059: of a comparison that a person opened, an agent reads the files whose both paths are open to it. The
/// others are withheld at their places, also when only one path of a renamed file is closed, and count. The person reads them all.
#[test]
fn read_when_files_are_closed_to_the_agent_should_withhold_them_at_their_places() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    compared.compare_as_a_person().expect("a person compares the branches");

    // Act
    let state = compared.files();

    // Assert
    assert_eq!(state["files"], listed_without(&CLOSED), "{state}");
    assert_eq!((&state["fileCount"], &state["firstFile"]), (&json!(ALL.len()), &json!(0)), "{state}");
    assert_eq!((&state["base"]["name"], &state["compare"]["name"]), (&json!(BASE), &json!(COMPARED)), "{state}");
    assert_eq!(telling(&[(FILES.to_owned(), state.to_string())], &CLOSED), Vec::<String>::new());
    assert_eq!(compared.shell().state(FILES)["files"], listed_without(&[]), "what the person sees");
}

/// Covers COMPARE-102, COMPARE-105 and LONGSTATE-001: a file that is withheld keeps its place in every part of the list, so that parts fit together.
#[test]
fn answer_request_when_an_agent_reads_the_files_in_parts_should_withhold_the_same_ones() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    compared.compare_as_a_person().expect("a person compares the branches");
    let expected = listed_without(&CLOSED);

    for index in 0..ALL.len() {
        // Act
        let request = AutomationRequest::ReadState { state: FILES.to_owned(), start: Some(index), count: Some(1) };
        let answer = compared.shell().context.update(|app| answer_request(request, app));

        // Assert
        let AutomationResponse::State { value: part, .. } = answer else { panic!("{FILES} is a long state: {answer:?}") };
        assert_eq!(part["files"], json!([expected[index]]), "{part}");
        assert_eq!((&part["firstFile"], &part["fileCount"]), (&json!(index), &json!(ALL.len())), "{part}");
    }
}

/// Covers COMPARE-101, COMPARE-102, COMPARE-105 and MCPOPTIONS-054: when a person has chosen a closed file, an agent reads only that the comparison is not open
/// to it, and neither its names nor its texts in any state, such as the tabs, the status bar, the navigation and the menus.
#[test]
fn answer_request_when_a_person_has_chosen_a_closed_file_should_tell_it_in_no_state() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    compared.compare_as_a_person().expect("a person compares the branches");

    for file in CLOSED {
        compared.choose_as_a_person(file).expect("a person chooses the file");
        assert_eq!(compared.comparison.right_text(), Ok(file.text()), "the person sees it");

        // Act
        let (active, files) = (compared.comparison.read_active(), compared.files());
        let told = compared.told(&[]);

        // Assert
        assert_eq!((active, &files["chosenFile"]), (withheld(), &withheld()), "{file:?}");
        assert_eq!(telling(&told, &CLOSED), Vec::<String>::new(), "states that tell of {file:?}");
    }
}

/// Covers COMPARE-101, COMPARE-102 and COMPARE-105: an agent reads the comparison of a file that is open to it as one in a tab of its own, with the commits as
/// the versions, whoever chose it. Nothing tells it of the closed files.
#[test]
fn answer_request_when_a_person_has_chosen_an_open_file_should_tell_an_agent_its_differences() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    compared.compare_as_a_person().expect("a person compares the branches");
    let commits = compared.commits();

    for file in OPEN {
        compared.choose_as_a_person(file).expect("a person chooses the file");

        // Act
        let (active, files) = (compared.comparison.read_active(), compared.files());
        let told = compared.told(&[]);

        // Assert
        let told_active = active.to_string();
        assert_eq!(files["chosenFile"]["path"], file.path, "{files}");
        assert_eq!(differences(&active).len(), 1, "{active}");
        assert_eq!(telling_text(&[(ACTIVE.to_owned(), told_active.clone())], &[file]), [ACTIVE], "{active}");
        // The version may be told by the short id.
        assert!(commits.iter().all(|commit| commit.get(..7).is_some_and(|short| told_active.contains(short))), "{commits:?} in {active}");
        assert_eq!(telling(&told, &CLOSED), Vec::<String>::new(), "states while {file:?} is chosen");
    }
}

/// Covers COMPARE-075 and COMPARE-105: the file after the chosen one is read ahead. When it is closed to the agent, no state tells of it.
#[test]
fn answer_request_when_a_closed_file_was_read_ahead_should_tell_it_in_no_state() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    compared.compare_as_a_person().expect("a person compares the branches");
    assert!(!compared.has_read(WOMBAT.path), "it was not read before");
    // In the tree the renamed file comes after this one.
    compared.choose_as_a_person(IBIS).expect("a person chooses the file");
    compared.wait_until("the next file was read ahead", |waiting| waiting.has_read(WOMBAT.path));
    compared.shell().settle();

    // Act
    let told = compared.told(&[]);

    // Assert
    assert_eq!(compared.files()["chosenFile"]["path"], IBIS.path);
    assert_eq!(telling(&told, &CLOSED), Vec::<String>::new());
}

/// Covers COMPARE-105 and MCPOPTIONS-059: the folders belong to the connection. An agent that was given the other folder reads the files there and the renamed
/// ones, one that was not reads none of them, also after the first one. Rustide's own folder is closed to both.
#[test]
fn read_when_only_one_agent_was_given_the_folder_should_tell_its_files_to_that_one() {
    // Arrange
    let (given, other) = (AgentConnectionId::new(1), AgentConnectionId::new(2));
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    let folder = FolderPlace::new(compared.repository.path("Side")).follow();
    compared.shell().context.update(|app| {
        AgentFolders::give(app, given, vec![folder]);
        AgentFolders::give(app, other, Vec::new());
    });
    compared.compare_as_a_person().expect("a person compares the branches");
    compared.choose_as_a_person(JERBOA).expect("a person chooses the file");

    // Act
    let files = [given, other].map(|connection| compared.read_as(connection, FILES)["files"].clone());
    let [active_given, active_other] = [given, other].map(|connection| compared.read_as(connection, ACTIVE));

    // Assert
    assert_eq!(files, [listed_without(&[QUOKKA]), listed_without(&CLOSED)]);
    assert_eq!((differences(&active_given).len(), &active_other), (1, &withheld()), "{active_given}");
}

/// Covers COMPARE-105 and MCPOPTIONS-059: a path whose folder is a link that leads outside is closed, although both branches have the file under a name in the
/// solution's folder. That holds for a link that is made while the comparison is open, too.
#[test]
fn answer_request_when_a_link_leads_outside_should_withhold_the_file() {
    for is_open_before in [false, true] {
        // Arrange
        let compared = ComparedCommitsShell::new().expect("the workbench opens");
        if !is_open_before {
            compared.lead_lane_outside().expect("the folder can be replaced");
        }
        compared.compare_as_a_person().expect("a person compares the branches");
        compared.choose_as_a_person(TAPIR).expect("a person chooses the file");
        if is_open_before {
            assert_eq!(differences(&compared.read_prepared(ACTIVE)).len(), 1, "it is open to the agent at first");
            compared.lead_lane_outside().expect("the folder can be replaced");
        }

        // Act
        let (active, files) = (compared.read_prepared(ACTIVE), compared.read_prepared(FILES));
        let told = compared.told_prepared();

        // Assert
        let closed = [CLOSED.as_slice(), &[TAPIR]].concat();
        assert_eq!((active, &files["chosenFile"]), (withheld(), &withheld()), "open before: {is_open_before}");
        assert_eq!(files["files"], listed_without(&closed), "open before: {is_open_before}");
        // Its name may be told as that of a changed file (GITBASE-085), its text may not.
        assert_eq!(telling_text(&told, &[TAPIR]), Vec::<String>::new(), "open before: {is_open_before}");
    }
}

/// Covers COMPARE-105 and MCPOPTIONS-059: when the solution is closed, its folder is no longer the agent's, and no file of the comparison is told to it.
#[test]
fn answer_request_when_the_solution_was_closed_should_tell_no_file() {
    // Arrange
    let compared = ComparedCommitsShell::new().expect("the workbench opens");
    compared.compare_as_a_person().expect("a person compares the branches");
    compared.choose_as_a_person(HERON).expect("a person chooses the file");
    let before = compared.files();
    compared.shell().run("file.close-solution", &[]);
    compared.shell().settle();

    // Act
    let told = [ACTIVE, FILES].map(|state| (state.to_owned(), read_state(compared.shell(), state).to_string()));

    // Assert
    assert_eq!(before["chosenFile"]["path"], HERON.path, "{before}");
    assert_eq!(telling(&told, &ALL), Vec::<String>::new(), "{told:?}");
}

/// Covers COMPARE-073, COMPARE-104 and COMPARE-105: the details of a compared commit, which an agent opens without a permission, give it no text of a closed
/// file. That they may name the changed files of the commit is left open.
#[test]
fn answer_request_when_an_agent_shows_a_compared_commit_should_tell_no_text_of_closed_files() {
    for side in ["base", "compare"] {
        // Arrange
        let compared = ComparedCommitsShell::new().expect("the workbench opens");
        compared.compare_as_a_person().expect("a person compares the branches");
        compared.choose_as_a_person(OKAPI).expect("a person chooses the file");

        // Act
        let answer = compared.run_as_an_agent("git.show-compared-commit", &[("side", side)]);

        // Assert
        assert!(has_run(&answer), "{side}: {answer:?}");
        assert_eq!(telling_text(&compared.told(&[&answer]), &CLOSED), Vec::<String>::new(), "{side}");
    }
}
