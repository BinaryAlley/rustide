//! Hostile-input tests for going on to the next file of two compared commits as an AI agent, in a tab that a person or another agent opened: nothing tells of
//! the files that are closed to it (specs/editor/comparison.md: COMPARE-041, COMPARE-104 and COMPARE-105). The agents may use the solution's folder only.

use std::error::Error;

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::CommandDispatcher;

use crate::{
    compared_commits_shell::{CHOOSE, FILES, HERON, IBIS, JERBOA, OKAPI, OPERATIONS, QUOKKA, field},
    compared_commits_ways_for_agents::COMPARE_COMMITS,
    compared_versions_shell::ComparedVersionsShell,
};

/// The agent that goes through the files. [`crate::compared_commits_shell::ComparedCommitsShell::read_prepared`] reads as this one.
const AGENT: AgentConnectionId = AgentConnectionId::new(1);

/// Another agent, which may use the same folder.
const OTHER_AGENT: AgentConnectionId = AgentConnectionId::new(2);

/// The commands that go on to another file.
const GOING_ON: [&str; 2] = ["comparison.next-difference", "comparison.previous-difference"];

/// The state with the text of the status bar.
const STATUS_BAR: &str = "shell.status-bar";

/// Closed files that the tests change beside the open ones, each group with what it is.
const CLOSED_FILES: [(&str, &[&str]); 4] = [
    ("none", &[]),
    ("one above the open files", &[QUOKKA.path]),
    ("some below the open files", &[JERBOA.path, OKAPI.path]),
    ("many on both sides", &[QUOKKA.path, "App/.rt/A.cs", "App/.rt/B.cs", JERBOA.path, OKAPI.path, "Side/A.cs", "Side/one two.cs", "Zebu.cs"]),
];

/// Creates the workbench with a commit that changes [`HERON`], [`IBIS`] and the files at the paths `closed`, and compares it with the one before as `opener`,
/// or as a person without one.
///
/// # Errors
///
/// Returns what could not be made.
fn compared_with(closed: &[&str], opener: Option<AgentConnectionId>) -> Result<ComparedVersionsShell, Box<dyn Error>> {
    let versions = ComparedVersionsShell::new()?;
    let repository = &versions.compared.repository;
    for file in [HERON, IBIS] {
        versions.stage(file, "working")?;
    }
    for path in closed {
        repository.write(path, "one\ntwo\n")?;
        repository.git(["add", "--force", "--", path])?;
    }
    repository.git(["commit", "--quiet", "--message", "Some files"])?;
    let before = repository.git(["rev-parse", "HEAD~1"])?.trim().to_owned();
    let after = repository.git(["rev-parse", "HEAD"])?.trim().to_owned();
    versions.refresh();
    let short: String = after.chars().take(8).collect();
    versions.compared.wait_until("the new commit is read", |waiting| waiting.shell().state("git.repository").to_string().contains(&short));
    let pairs = [("commit", before.as_str()), ("other-commit", after.as_str())];
    let outcome = match opener {
        Some(connection) => versions.compared.run_as(connection, COMPARE_COMMITS, &pairs),
        None => versions.compared.shell().run(COMPARE_COMMITS, &pairs),
    };
    versions.compared.finish();
    if outcome == CommandOutcome::Completed { Ok(versions) } else { Err(format!("{outcome:?}").into()) }
}

/// Returns whether each of [`GOING_ON`] is enabled for the agent.
fn is_enabled(versions: &ComparedVersionsShell) -> [bool; 2] {
    let ask = |app: &mut App| GOING_ON.map(|id| CommandDispatcher::is_enabled(app, CommandId::new(id)));
    versions.compared.shell().context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(AGENT)), ask))
}

/// Runs `id` as the agent and returns everything that this tells it, in the order in which it is told: the answer, its operations and the status bar at once,
/// and the operations, the status bar, the chosen file and whether the commands are enabled at the end.
fn told_by_going_on(versions: &ComparedVersionsShell, id: &'static str) -> String {
    let compared = &versions.compared;
    let answer = compared.run_as(AGENT, id, &[]);
    let early = [compared.read_as(AGENT, OPERATIONS), field(&compared.read_as(AGENT, STATUS_BAR), "text")];
    compared.ended_operations_of(AGENT);
    compared.finish();
    let late = [compared.read_prepared(OPERATIONS), field(&compared.read_prepared(STATUS_BAR), "text"), field(&compared.read_prepared(FILES), "chosenFile")];
    format!("{id}: {answer:?}, at once {early:?}, at the end {late:?}, enabled {:?}", is_enabled(versions))
}

/// Covers COMPARE-041, COMPARE-104 and COMPARE-105: an agent goes through all files and beyond the last and the first one, in a tab that a person or another
/// agent opened. The answers, the operations, the messages in their order and what is enabled are the same whether or not there are closed files, how many
/// there are, and on which side of the open ones.
#[test]
fn run_when_an_agent_goes_through_all_files_should_tell_the_same_whatever_is_closed() {
    for opener in [None, Some(OTHER_AGENT)] {
        let mut traces = Vec::new();
        for (case, closed) in CLOSED_FILES {
            // Arrange
            let versions = compared_with(closed, opener).expect("the comparison opens");
            versions.compared.run_as(AGENT, CHOOSE, &[("path", HERON.path)]);
            versions.compared.ended_operations_of(AGENT);
            versions.compared.finish();
            let mut told = vec![format!("{:?}", is_enabled(&versions))];

            // Act
            for id in [GOING_ON[0]; 5].into_iter().chain([GOING_ON[1]; 6]) {
                told.push(told_by_going_on(&versions, id));
            }
            traces.push((case, told));
        }

        // Assert
        let (_, without) = &traces[0];
        assert!(without.iter().any(|told| told.contains(IBIS.path)), "the agent goes on to the other file: {without:#?}");
        for (case, told) in &traces {
            for (step, (with, expected)) in told.iter().zip(without).enumerate() {
                assert_eq!(with, expected, "opened by {opener:?}, closed files: {case}, step {step}");
            }
        }
    }
}

/// Covers COMPARE-041 and COMPARE-105: while a closed file is chosen, the agent is refused with the same sentence and told the same of both commands, wherever
/// the file stands in the list and whether or not an open file comes after it.
#[test]
fn run_when_a_closed_file_is_chosen_should_tell_the_same_wherever_it_stands() {
    // Arrange
    let versions = compared_with(&["Aardvark.cs", "Side/One.cs", "Side/Two.cs", "Zebu.cs"], None).expect("the comparison opens");
    let mut told = Vec::new();
    for path in ["Side/One.cs", "Side/Two.cs", "Aardvark.cs", "Zebu.cs"] {
        versions.compared.shell().run(CHOOSE, &[("path", path)]);
        versions.compared.finish();

        // Act
        let answers = GOING_ON.map(|id| versions.compared.run_as(AGENT, id, &[]));
        versions.compared.finish();

        // Assert
        assert!(answers.iter().all(|answer| matches!(answer, CommandOutcome::Failed { .. })), "{path}: {answers:?}");
        let operations = versions.compared.ended_operations_of(AGENT);
        told.push(format!("{answers:?} {operations:?} {:?} {}", is_enabled(&versions), versions.compared.read_prepared(STATUS_BAR)["text"]));
    }
    assert_eq!(told.iter().filter(|text| **text != told[0]).collect::<Vec<_>>(), Vec::<&String>::new(), "as for the first: {}", told[0]);
}

/// Covers COMPARE-041 and COMPARE-105: from the only open file there is no other one for the agent. The names decide that, so it is told as if the closed files
/// were not there, and the person who opened the tab still goes on to them.
#[test]
fn run_when_only_closed_files_are_left_should_tell_an_agent_that_there_are_no_more() {
    // Arrange
    let versions = compared_with(&[QUOKKA.path, OKAPI.path], None).expect("the comparison opens");
    versions.compared.run_as(AGENT, CHOOSE, &[("path", IBIS.path)]);
    versions.compared.ended_operations_of(AGENT);
    versions.compared.finish();

    // Act
    let told = [GOING_ON[0]; 4].map(|id| told_by_going_on(&versions, id));
    let chosen_by_the_agent = versions.compared.shell().state("comparison.files")["chosenFile"]["path"].clone();
    for _ in 0..3 {
        versions.compared.shell().run(GOING_ON[0], &[]);
        versions.compared.finish();
    }

    // Assert
    let chosen_by_a_person = versions.compared.shell().state("comparison.files")["chosenFile"]["path"].clone();
    assert_eq!(chosen_by_the_agent, IBIS.path, "{told:#?}");
    assert_eq!(chosen_by_a_person, OKAPI.path);
    assert!(told.iter().all(|text| !text.contains("next file") && !text.contains("another file")), "{told:#?}");
}
