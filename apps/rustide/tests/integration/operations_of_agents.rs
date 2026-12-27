//! Hostile-input tests for the operations of AI agents, the answer that one has started and the state `editor.agent-commands` (specs/editor/comparison.md:
//! COMPARE-041, COMPARE-104 and COMPARE-105; specs/git/git-repository-window.md: GITHISTORY-050; specs/options/mcp-page.md: MCPOPTIONS-059 and
//! MCPOPTIONS-062). The agents may use the solution's folder only, unless a test says otherwise.

use std::error::Error;

use rustide_commands::{AgentConnectionId, CommandOutcome};
use rustide_user_interface::{AgentFolders, FolderPlace, OUTSIDE_REFUSAL};
use serde_json::{Value, json};

use crate::{
    commit_details_tab_for_agents::{OPEN_IN_TAB, workbench},
    compared_commits_shell::{CHOOSE, ComparedCommitsShell, HERON, IBIS, OKAPI, OPERATIONS, QUOKKA, TAPIR, field, telling},
};

/// The agent that may use the solution's folder. [`ComparedCommitsShell::read_prepared`] reads as this one.
const AGENT: AgentConnectionId = AgentConnectionId::new(1);

/// The agent that a test gives the folder `Side` as well.
const GIVEN: AgentConnectionId = AgentConnectionId::new(2);

/// The command that goes to the next difference.
const NEXT: &str = "comparison.next-difference";

/// The command that goes to the previous difference.
const PREVIOUS: &str = "comparison.previous-difference";

/// The command that collapses or expands a folder of the files.
const TOGGLE_FOLDER: &str = "git.toggle-compared-folder";

/// Compares both branches as a person, and gives [`GIVEN`] the folder `Side`.
fn compared() -> Result<ComparedCommitsShell, Box<dyn Error>> {
    let compared = ComparedCommitsShell::new()?;
    let side = FolderPlace::new(compared.repository.path("Side")).follow();
    compared.shell().context.update(|app| {
        AgentFolders::give(app, AGENT, Vec::new());
        AgentFolders::give(app, GIVEN, vec![side]);
    });
    compared.compare_as_a_person()?;
    Ok(compared)
}

/// Returns the message of the last of `operations`, in lowercase, or an empty text without one.
fn last_message(operations: &[Value]) -> String {
    operations.last().and_then(|operation| operation["message"].as_str()).unwrap_or_default().to_lowercase()
}

/// Covers COMPARE-105 and MCPOPTIONS-062: an agent chooses a file in a folder that only it was given and goes on from there.
/// Another agent reads none of these operations, and no state names to it a file that it may not use. A person reads the operations.
#[test]
fn run_when_another_agent_works_in_a_closed_folder_should_tell_an_agent_nothing_of_it() {
    // Arrange
    let compared = compared().expect("the comparison opens");

    // Act
    let mut answers = Vec::new();
    for (id, pairs) in [(CHOOSE, vec![("path", OKAPI.path)]), (NEXT, Vec::new()), (NEXT, Vec::new())] {
        answers.push(compared.run_as(GIVEN, id, &pairs));
        compared.ended_operations_of(GIVEN);
        compared.finish();
    }

    // Assert
    let told: Vec<(String, String)> = compared.told_prepared().into_iter().filter(|(id, _)| !id.starts_with("git.")).collect();
    assert!(matches!(answers[0], CommandOutcome::Started { .. }), "{answers:?}");
    assert!(!compared.operations_of(GIVEN).is_empty(), "the agent itself reads them");
    assert!(compared.shell().state(OPERATIONS)["operations"].as_array().is_some_and(|all| !all.is_empty()), "a person reads them");
    assert_eq!(compared.operations_of(AGENT), Vec::<Value>::new());
    assert_eq!(telling(&told, &[OKAPI]), Vec::<String>::new());
}

/// Covers COMPARE-105: what is said of a file that cannot be compared names it only to an agent that may use it. A person, or an agent that was given the
/// folder, chooses a file there that the list does not have. Another agent reads its name in no state.
#[test]
fn run_when_a_closed_file_cannot_be_chosen_should_not_name_it_to_another_agent() {
    let mut naming = Vec::new();
    for by_whom in ["a person", "another agent"] {
        // Arrange
        let compared = compared().expect("the comparison opens");
        let pairs = [("path", "Side/Axolotl.cs")];

        // Act
        drop(if by_whom == "a person" { compared.shell().run(CHOOSE, &pairs) } else { compared.run_as(GIVEN, CHOOSE, &pairs) });
        compared.ended_operations_of(GIVEN);
        compared.finish();

        // Assert
        let told = compared.told_prepared();
        naming.extend(told.into_iter().filter(|(_, value)| value.contains("Axolotl")).map(|(id, value)| {
            let text = serde_json::from_str::<Value>(&value).unwrap_or_default()["text"].clone();
            format!("chosen by {by_whom}: {id}: {text}")
        }));
    }
    assert_eq!(naming, Vec::<String>::new());
}

/// Covers COMPARE-105: what a person is told of a file that the comparison or the commit does not have names it to no agent when only a link in its path leads
/// outside. A person reads the name.
#[test]
fn run_when_a_person_names_a_missing_file_behind_a_link_should_not_name_it_to_an_agent() {
    for id in [CHOOSE, "git.choose-commit-file", OPEN_IN_TAB] {
        // Arrange
        let (versions, commit) = workbench("App").expect("the workbench opens");
        let compared = &versions.compared;
        if id == CHOOSE {
            compared.compare_as_a_person().expect("the comparison opens");
        } else {
            compared.shell().run(OPEN_IN_TAB, &[("commit", &commit)]);
            versions.wait_for(QUOKKA, ["before", "after"]);
        }
        compared.lead_lane_outside().expect("the folder can be replaced");
        let path = ("path", "App/Lane/Axolotl.cs");
        let pairs = if id == OPEN_IN_TAB { vec![path, ("commit", commit.as_str())] } else { vec![path] };

        // Act
        drop(compared.shell().run(id, &pairs));
        compared.shell().settle();

        // Assert
        let said = compared.shell().state("shell.status-bar").to_string();
        let naming: Vec<String> = compared.told_prepared().into_iter().filter(|(_, value)| value.contains("Axolotl")).map(|(state, _)| state).collect();
        assert!(said.contains("Axolotl"), "{id}: a person reads it: {said}");
        assert_eq!(naming, Vec::<String>::new(), "{id}");
    }
}

/// Covers COMPARE-105 and MCPOPTIONS-062: an agent that chooses a file behind a link is refused with the sentence of a file outside, by the operation and in
/// the status bar, in the same way whether or not the file is in the list. Where the link leads is not named.
#[test]
fn run_when_a_link_closes_the_chosen_file_should_refuse_it_alike_whether_or_not_it_is_there() {
    // Act
    let [listed, missing] = [TAPIR.path, "App/Lane/Nothing.cs"].map(|path| said_behind_a_link(CHOOSE, path));

    // Assert
    assert!(listed.contains(OUTSIDE_REFUSAL), "{listed}");
    assert_eq!(missing, listed, "the file that is not in the list, and the one that is");
}

/// Covers COMPARE-105 and MCPOPTIONS-062: a folder of the list that a link leads outside is refused in the same way as one there that the list does not have.
#[test]
fn run_when_a_link_closes_the_folder_should_refuse_it_alike_whether_or_not_it_is_there() {
    // Act
    let [listed, missing] = ["App/Lane", "App/Lane/Nothing"].map(|path| said_behind_a_link(TOGGLE_FOLDER, path));

    // Assert
    assert!(listed.contains(OUTSIDE_REFUSAL), "{listed}");
    assert_eq!(missing, listed, "the folder that is not in the list, and the one that is");
}

/// Runs `id` as an agent for `path`, which is in `App/Lane`, after that folder has become a link that leads outside. Returns everything that is said of it,
/// with "the file" in the place of the path.
///
/// # Panics
///
/// Panics when that names where the link leads, or when the comparison does not open.
#[expect(clippy::expect_used, reason = "a test helper: without what it sets up the test cannot go on")]
fn said_behind_a_link(id: &'static str, path: &str) -> String {
    let compared = compared().expect("the comparison opens");
    compared.run_as(AGENT, CHOOSE, &[("path", HERON.path)]);
    compared.ended_operations_of(AGENT);
    compared.lead_lane_outside().expect("the folder can be replaced");
    let target = compared.outside().file_name().map_or_default(|name| name.to_string_lossy().into_owned());
    let answer = compared.run_as(AGENT, id, &[("path", path)]);
    let operations = compared.ended_operations_of(AGENT);
    let answered = if let CommandOutcome::Failed { message } = &answer { message.clone() } else { format!("{answer:?}") };
    let status = field(&compared.read_prepared("shell.status-bar"), "text").to_string();
    let said = format!("the answer: {answered}, the operations: {operations:?}, the status bar: {status}").replace(path, "the file");
    assert!(!target.is_empty() && !said.contains(&target), "{path}: {said}");
    said
}
/// Covers COMPARE-105: a choice before whose look has ended another file is chosen has failed. Its message does not name the closed file that a person has
/// chosen in its place, and neither does any other state.
#[test]
fn run_when_a_person_chooses_a_closed_file_meanwhile_should_fail_without_naming_it() {
    // Arrange
    let compared = compared().expect("the comparison opens");

    // Act
    let answer = compared.run_as(AGENT, CHOOSE, &[("path", IBIS.path)]);
    let running = compared.operations_of(AGENT);
    compared.choose_as_a_person(OKAPI).expect("a person chooses it");
    let operations = compared.ended_operations_of(AGENT);

    // Assert
    let told: Vec<(String, String)> = compared.told_prepared().into_iter().filter(|(id, _)| !id.starts_with("git.")).collect();
    assert!(matches!(answer, CommandOutcome::Started { .. }), "{answer:?}");
    assert_eq!(running.last().map(|operation| (&operation["status"], &operation["message"])), Some((&json!("running"), &Value::Null)), "{running:?}");
    assert_eq!(operations.last().map(|operation| &operation["status"]), Some(&json!("failed")), "{operations:?}");
    assert!(!last_message(&operations).is_empty() && !last_message(&operations).contains("okapi"), "{operations:?}");
    assert_eq!(telling(&told, &[OKAPI]), Vec::<String>::new());
}

/// Covers COMPARE-041 and COMPARE-105: going on past a file that a link has closed, no operation and no message names it, its folder or where the link leads,
/// while the operations run and after their end.
#[test]
fn run_when_an_agent_goes_on_past_a_file_behind_a_link_should_name_it_in_no_operation() {
    // Arrange
    let compared = compared().expect("the comparison opens");
    compared.run_as(AGENT, CHOOSE, &[("path", HERON.path)]);
    compared.ended_operations_of(AGENT);
    compared.finish();
    compared.lead_lane_outside().expect("the folder can be replaced");
    let target = compared.outside().file_name().map_or_default(|name| name.to_string_lossy().to_lowercase());

    // Act
    let mut told = String::new();
    for id in [PREVIOUS, PREVIOUS, PREVIOUS, NEXT] {
        let answer = compared.run_as(AGENT, id, &[]);
        let early = [compared.read_as(AGENT, OPERATIONS), compared.read_as(AGENT, "shell.status-bar")];
        compared.ended_operations_of(AGENT);
        compared.finish();
        let late = [compared.read_prepared(OPERATIONS), compared.read_prepared("shell.status-bar"), compared.read_prepared("comparison.active")];
        told.push_str(&format!("{answer:?} {early:?} {late:?}\n").to_lowercase());
    }

    // Assert
    assert_eq!(compared.shell().state("comparison.files")["chosenFile"]["path"], json!(HERON.path), "the comparison stays");
    assert_eq!(["tapir", "lane", target.as_str()].map(|word| told.contains(word)), [false; 3], "{told}");
}

/// Covers GITHISTORY-050 and COMPARE-105: opening the details of a commit answers "completed", also with a file, because the state of what it opened says the
/// rest.
#[test]
fn run_when_an_agent_opens_a_commit_with_a_file_should_answer_that_it_is_completed() {
    // Arrange
    let (versions, commit) = workbench("App").expect("the workbench opens");

    // Act
    let answer = versions.compared.run_as(AGENT, OPEN_IN_TAB, &[("commit", &commit), ("path", HERON.path)]);
    versions.wait_for(HERON, ["before", "after"]);

    // Assert
    assert_eq!(answer, CommandOutcome::Completed);
}

/// Covers COMPARE-105: the operations are those whose number an agent was told. Opening the details of a commit with a file tells none, because the state of
/// what it opened says the rest, so it adds no operation either.
#[test]
fn run_when_an_agent_opens_a_commit_with_a_file_should_add_no_operation_that_it_was_not_told_of() {
    // Arrange
    let (versions, commit) = workbench("App").expect("the workbench opens");

    // Act
    versions.compared.run_as(AGENT, OPEN_IN_TAB, &[("commit", &commit), ("path", HERON.path)]);
    versions.wait_for(HERON, ["before", "after"]);

    // Assert
    assert_eq!(versions.compared.ended_operations_of(AGENT), Vec::<Value>::new());
}

/// Covers GITHISTORY-050 and COMPARE-105: when the file with which an agent opens a commit turns out later not to be shown, the state of the tab tells that
/// agent why, whether the tab is new or open already. Another agent reads nothing of it, and there is no operation. Choosing a file ends it.
#[test]
fn run_when_the_file_of_an_opened_commit_is_refused_later_should_tell_the_agent_in_the_state_of_the_tab() {
    for is_open_already in [false, true] {
        for (path, expected) in [(TAPIR.path, OUTSIDE_REFUSAL), ("App/Nothing.cs", "App/Nothing.cs is not one of the files of this commit.")] {
            // Arrange
            let (versions, commit) = workbench("App").expect("the workbench opens");
            let compared = &versions.compared;
            if is_open_already {
                compared.shell().run(OPEN_IN_TAB, &[("commit", &commit)]);
                versions.wait_for(QUOKKA, ["before", "after"]);
            }
            compared.lead_lane_outside().expect("the folder can be replaced");
            let read = |agent: AgentConnectionId| {
                let documents = compared.read_as(agent, "shell.documents");
                let told = documents["documents"].as_array().into_iter().flatten().find(|entry| entry["isActive"] == json!(true)).cloned();
                told.unwrap_or_default()["state"]["pathProblem"].clone()
            };

            // Act
            let answer = compared.run_as(AGENT, OPEN_IN_TAB, &[("commit", &commit), ("path", path)]);
            compared.shell().settle();
            versions.wait_for(QUOKKA, ["before", "after"]);
            let (own, of_another) = (read(AGENT), read(GIVEN));
            let operations = compared.ended_operations_of(AGENT);
            compared.shell().run("git.choose-commit-file", &[("path", HERON.path)]);

            // Assert
            let case = format!("open already: {is_open_already}, {path}");
            assert_eq!((answer, own, of_another), (CommandOutcome::Completed, json!(expected), Value::Null), "{case}");
            assert_eq!((operations, read(AGENT)), (Vec::new(), Value::Null), "{case}");
        }
    }
}
