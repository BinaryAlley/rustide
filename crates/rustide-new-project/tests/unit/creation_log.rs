//! Unit tests for [`CreationLog`].

use std::path::{Path, PathBuf};

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_host_protocol::LeftOutStep;
use rustide_user_interface::{AgentFolders, FileAccess, FolderPlace, StatePart, TextByReader};
use serde_json::{Value, json};

use crate::{
    addition_log::AdditionResult,
    creation_log::{CreationEnd, CreationLog},
    error::CreationProblem,
    followed_creation::KeptFiles,
    stop_signal::StopSignal,
    wanted_creation::{SolutionPlace, WantedCreation},
};

/// The agent of these tests.
const CONNECTION: AgentConnectionId = AgentConnectionId::new(7);

/// Returns what a person may use, and what an agent may use whose only folder is `mine`.
fn accesses(mine: &Path) -> [FileAccess; 2] {
    TestAppContext::single().update(|app| {
        AgentFolders::give(app, CONNECTION, vec![FolderPlace::new(mine)]);
        [CommandOrigin::User, CommandOrigin::Agent(Some(CONNECTION))].map(|origin| FileAccess::of(app, origin))
    })
}

/// Returns the project `Zanzibar` in `folder`, for a new solution there.
fn wanted(folder: &Path) -> WantedCreation {
    WantedCreation {
        kind: "console".to_owned(),
        language: None,
        group: None,
        framework: None,
        name: "Zanzibar".to_owned(),
        project_folder: folder.join("Zanzibar"),
        options: Vec::new(),
        solution: SolutionPlace::New { name: "Zanzibar".to_owned(), folder: folder.to_path_buf() },
    }
}

/// Returns the last creation of `log` as whoever has `access` reads it.
fn last(log: &CreationLog, access: &FileAccess) -> Value {
    log.state_for(access, StatePart::default()).get("creations").and_then(Value::as_array).and_then(|all| all.last().cloned()).unwrap_or_default()
}

/// Returns each way in which a creation ends, with its word and what an agent reads that must not know of the project.
fn endings() -> Vec<(CreationEnd, &'static str, &'static str)> {
    let broken = |problem, count| CreationEnd::Broken { problem, kept: KeptFiles { paths: vec![PathBuf::from("Zanzibar.cs"); count], count } };
    let step = LeftOutStep { description: Some("Runs setup.cmd".to_owned()), instructions: None };
    vec![
        (
            CreationEnd::Succeeded { message: TextByReader::new("Zanzibar was created."), left_out_steps: vec![step] },
            "succeeded",
            "A project outside the folders AI agents may use was created.",
        ),
        (broken(CreationProblem::Cancelled, 0), "cancelled", "The project was not created."),
        (broken(CreationProblem::failed("Zanzibar is full."), 2), "failed", "The project could not be created."),
    ]
}

/// Covers NEWPROJ-093 and NEWPROJ-099: a creation runs until it ends. A person reads all of it, and an agent whose folders do not have it reads only its
/// number, its result and a sentence.
#[test]
fn state_for_when_the_project_is_outside_should_not_name_it_to_an_agent() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let [person, agent] = accesses(&folder.path().join("Elsewhere"));
    for (end, result, sentence) in endings() {
        let mut log = CreationLog::default();
        let number = log.start(wanted(folder.path()), true, StopSignal::new());
        let running = (log.running().is_some(), last(&log, &agent));

        // Act
        log.finish(end);

        // Assert
        let hidden = |word: &str, message: &str| {
            json!({
                "number": 1, "kind": null, "language": null, "name": "a project outside the folders AI agents may use", "projectFolder": null,
                "solution": null, "result": word, "message": message, "leftOutSteps": [], "keptFiles": [], "keptFileCount": 0,
            })
        };
        assert_eq!((number, running), (1, (true, hidden("running", "A project outside the folders AI agents may use is being created..."))));
        assert_eq!(last(&log, &agent), hidden(result, sentence), "case: {result}");
        let read = last(&log, &person);
        assert!(read["name"] == "Zanzibar" && read["kind"] == "console" && read["message"].as_str().unwrap_or_default().contains("Zanzibar"), "{read}");
        assert_eq!((read["result"].as_str(), log.running().is_none()), (Some(result), true));
    }
}

/// Covers NEWPROJ-060, NEWPROJ-095 and NEWPROJ-099: in its own folder an agent reads everything of its creation, and of a person's all but the kind and its
/// steps.
#[test]
fn state_for_when_the_project_is_inside_should_keep_only_the_kind_of_a_person() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let [_, agent] = accesses(folder.path());
    for is_a_persons in [true, false] {
        for (end, result, _) in endings() {
            let mut log = CreationLog::default();
            log.start(wanted(folder.path()), is_a_persons, StopSignal::new());
            log.set_language(Some("C#".to_owned()));
            log.set_solution(folder.path().join("Zanzibar.slnx"));

            // Act
            log.finish(end);

            // Assert
            let read = last(&log, &agent);
            let step_count = usize::from(result == "succeeded" && !is_a_persons);
            assert_eq!(read["kind"].is_null(), is_a_persons, "{read}");
            assert_eq!(read["leftOutSteps"].as_array().map(Vec::len), Some(step_count), "{read}");
            assert_eq!((&read["language"], &read["keptFileCount"]), (&json!("C#"), &json!(if result == "failed" { 2 } else { 0 })), "{read}");
            assert!(read["solution"].as_str().unwrap_or_default().ends_with("Zanzibar.slnx"), "{read}");
            assert_eq!(read["message"].as_str().unwrap_or_default().contains("2 files"), result == "failed", "{read}");
        }
    }
}

/// Covers NEWPROJ-093: only the last creations are kept, their numbers go on, and a part of them can be read.
#[test]
fn start_when_there_were_many_should_forget_the_oldest() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let [person, _] = accesses(folder.path());
    let mut log = CreationLog::default();
    let before = (log.running().is_some(), log.message());

    // Act
    for _ in 0..25 {
        log.start(wanted(folder.path()), false, StopSignal::new());
        log.finish(CreationEnd::Broken { problem: CreationProblem::Cancelled, kept: KeptFiles::default() });
    }

    // Assert
    let state = log.state_for(&person, StatePart::default());
    assert_eq!(before, (false, None));
    assert_eq!((&state["creationCount"], &state["creations"][0]["number"]), (&json!(20), &json!(6)));
    assert_eq!(last(&log, &person)["number"], json!(25));
    assert_eq!(log.message().map(|message| message.text().to_owned()).as_deref(), Some("Zanzibar was not created."));
}

/// What there is to say about no creation changes nothing.
#[test]
fn finish_when_there_is_no_creation_should_do_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let [person, _] = accesses(folder.path());
    let mut log = CreationLog::default();

    // Act
    log.set_language(None);
    log.set_solution(PathBuf::from("Shop.slnx"));
    log.finish(CreationEnd::Broken { problem: CreationProblem::Cancelled, kept: KeptFiles::default() });

    // Assert
    assert_eq!(log.state_for(&person, StatePart::default())["creationCount"], json!(0));
}

/// Covers NEWPROJ-111: the ending of a creation is known by its number, with what a person reads about it, and there is none while it runs.
#[test]
fn ending_when_a_creation_runs_or_has_ended_should_tell_them_apart() {
    // Arrange
    let mut log = CreationLog::default();
    let number = log.start(wanted(Path::new("place")), true, StopSignal::new());
    let running = log.ending(number).is_none();

    // Act
    log.finish(CreationEnd::Broken { problem: CreationProblem::failed("Zanzibar is full."), kept: KeptFiles::default() });

    // Assert
    let ending = log.ending(number).map(|(result, message)| (result, message.text().contains("Zanzibar is full.")));
    assert_eq!((running, ending), (true, Some((AdditionResult::Failed, true))));
    assert!(log.ending(number + 1).is_none());
}
