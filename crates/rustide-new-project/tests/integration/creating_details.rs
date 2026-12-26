//! Integration tests for what the tests of the commands leave out: solution folders, the documents, and what an agent reads of the host's reasons
//! (specs/shell/new-project.md, NEWPROJ-043, NEWPROJ-044, NEWPROJ-098 to NEWPROJ-100).

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_host_protocol::{CreateProjectOutcome, CreationRefusal, LeftOutStep, MissingOffer};
use rustide_user_interface::Evaluations;
use rustide_workspace::{EvaluationCause, EvaluationWork};
use serde_json::{Value, json};

use crate::{
    creation_shell::{ADD_NEW, CREATIONS, CreationShell, KINDS, NEW, last_of, write_file},
    new_project_shell::{ADD_EXISTING, AGENT, SOLUTION, failure, succeeded},
};

/// The name of a place that no agent may read of.
const SECRET: &str = "Zanzibar";

/// Covers NEWPROJ-043 and NEWPROJ-044: the project goes into the named solution folder or into the solution itself, only that line is new, and the open
/// document stays open beside the code file of the project.
#[test]
fn add_new_project_when_it_is_created_should_only_add_a_line_and_a_document() {
    for (folder, line) in [("", "\n  <Project Path=\"New/Gate/Gate.csproj\" />"), ("Tools", "\n    <Project Path=\"New/Gate/Gate.csproj\" />")] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        // The solution is read again with this, and then has the solution folder that the shell has written into its file.
        creation.shell.run(ADD_EXISTING, &[("path", "Library/Library.csproj")]);
        let old = creation.shell.files.write("Shop/App/Old.cs", "class Old;");
        creation.shell.run("file.open-file", &[("path", &old.to_string_lossy())]);

        // Act
        let pairs = [("kind", "console"), ("name", "Gate"), ("location", "New"), ("folder", folder)];
        creation.begin(false, ADD_NEW, &pairs).expect("the creation starts");
        creation.creating_host().expect("the host is asked to create").create();
        let ended = creation.ended();

        // Assert
        let text = creation.shell.solution_text();
        assert_eq!(ended["result"], succeeded(), "case: {folder:?}: {ended}");
        assert!(text.contains(line) && text.contains("<!-- kept -->") && text.contains("App/App.csproj"), "case: {folder:?}: {text}");
        let documents: BTreeSet<String> = creation.documents().into_iter().collect();
        assert_eq!(documents, BTreeSet::from(["Old.cs".to_owned(), "Program.cs".to_owned()]), "case: {folder:?}");
    }
}

/// Covers NEWPROJ-044 and FILEOP-094: a tab with the solution file shows the line of the project that was created, without unsaved edits. Otherwise the user
/// goes on writing in a text that is not the one of the file.
#[test]
fn add_new_project_when_the_solution_file_is_in_a_tab_should_follow_the_file_there() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let path = creation.shell.files.solution_path().to_string_lossy().into_owned();
    creation.shell.run("file.open-file", &[("path", &path)]);
    creation.begin_gate(false, false).expect("the creation starts");

    // Act
    creation.creating_host().expect("the host is asked to create").create();
    let ended = creation.ended();

    // Assert
    let state = creation.shell.state("shell.documents");
    let documents = state.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    let tab = documents.into_iter().find(|document| document.get("path") == Some(&json!(path))).unwrap_or_default();
    let on_disk = creation.shell.solution_text();
    assert!(ended["result"] == succeeded() && on_disk.contains("Gate.csproj"), "{ended}: {on_disk}");
    assert_eq!((tab.pointer("/state/text"), tab.get("isDirty")), (Some(&json!(on_disk)), Some(&json!(false))), "{tab}");
}

/// Covers NEWPROJ-046, NEWPROJ-057 and NEWPROJ-100: no state that an agent reads names a place that only the host has named.
#[test]
fn creations_when_the_host_names_a_place_outside_should_have_it_in_no_state_of_an_agent() {
    let path = || format!("C:/{SECRET}/a.cs");
    let not_offered = CreationRefusal::NotOffered {
        missing: MissingOffer::Framework,
        name: "net99.0".to_owned(),
        sdk_version: "11.0.101".to_owned(),
        global_json_path: Some(path()),
    };
    let refused = |reason| CreateProjectOutcome::Refused { reason };
    let outcomes = [
        CreateProjectOutcome::Failed { message: path() },
        refused(CreationRefusal::NoSdk { requested_version: Some("99.0.100".to_owned()), global_json_path: Some(path()) }),
        refused(not_offered),
        refused(CreationRefusal::OutsideFolder { path: path() }),
        refused(CreationRefusal::AlreadyExists { path: path() }),
    ];
    for (number, outcome) in outcomes.into_iter().enumerate() {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        creation.begin_gate(true, true).expect("the creation starts");
        let mut host = creation.creating_host().expect("the host is asked to create");

        // Act
        host.respond(outcome);
        drop(host);
        let by_a_person = creation.ended();

        // Assert
        assert!(by_a_person["message"].as_str().unwrap_or_default().contains(SECRET), "case: {number}: {by_a_person}");
        for state in [CREATIONS, KINDS, "shell.status-bar", "shell.question"] {
            let read = creation.shell.state_for_an_agent(state).to_string();
            assert!(!read.contains(SECRET), "case: {number}: {state}: {read}");
        }
    }
}

/// Covers NEWPROJ-094 and NEWPROJ-095: once the solution file has the projects, the creation has succeeded, also when the new solution was not opened because
/// somebody changed something meanwhile and chose Cancel. The message says so, an agent reads none of the reason, and nothing is taken away.
#[test]
fn new_project_when_the_new_solution_is_not_opened_should_succeed_and_say_so() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    creation.begin_gate(false, true).expect("the creation starts");
    let mut host = creation.creating_host().expect("the host is asked to create");
    creation.shell.change_solution_file(Ok(SOLUTION));

    // Act
    host.create();
    let question = creation.wait_for_question();
    creation.answer(CommandOrigin::User, "cancel");
    let ended = creation.ended();

    // Assert
    let by_an_agent = last_of(&creation.shell.state_for_an_agent(CREATIONS));
    let messages = [&ended, &by_an_agent].map(|state| state["message"].as_str().unwrap_or_default().to_owned());
    assert!(question.is_some(), "what is unsaved is asked about before anything closes");
    assert_eq!((&ended["result"], creation.open_solution()), (&succeeded(), Some(creation.shell.files.solution_path())), "{ended}");
    assert!(messages[0].contains("not opened") && !messages[1].contains("Cancel") && messages[1].contains("Not everything"), "{messages:?}");
    assert!(fs::read_to_string(creation.shell.files.path("Shop/New/River/River.slnx")).unwrap_or_default().contains("Gate/Gate.csproj"));
}

/// Covers NEWPROJ-094, NEWPROJ-101 and RECENTSLN-010: another program damages the new solution file right after it was written. That is noticed before anything
/// closes, so the solution that was open stays with its documents.
#[test]
fn new_project_when_the_new_solution_file_is_damaged_should_leave_the_open_solution() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let old = creation.shell.files.write("Shop/App/Old.cs", "class Old;");
    creation.shell.run("file.open-file", &[("path", &old.to_string_lossy())]);
    let solution = creation.path("Shop/New/River/River.slnx");
    creation.begin_gate(false, true).expect("the creation starts");
    creation.creating_host().expect("the host is asked to create").create();
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline && !fs::read_to_string(&solution).unwrap_or_default().contains("Gate.csproj") {
        if !creation.shell.take_steps(1) {
            thread::park_timeout(Duration::from_millis(5));
            creation.shell.context.executor().advance_clock(Duration::from_millis(5));
        }
    }

    // Act
    write_file(&solution, "<Solution");
    let ended = creation.ended();

    // Assert
    assert_eq!(ended["result"], succeeded(), "{ended}");
    assert!(ended["message"].as_str().is_some_and(|message| message.contains("not opened")), "{ended}");
    assert_eq!((creation.open_solution(), creation.documents()), (Some(creation.shell.files.solution_path()), vec!["Old.cs".to_owned()]));
}

/// Covers NEWPROJ-095: when the solution file of the host cannot be read, the creation has failed, and everything of it goes again.
#[test]
fn new_project_when_the_new_solution_file_is_broken_should_take_everything_away() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    creation.begin_gate(false, true).expect("the creation starts");
    let mut host = creation.creating_host().expect("the host is asked to create");

    // Act
    host.plan_honestly();
    host.write();
    write_file(&host.solution_file().expect("a solution was asked for"), "this is no solution");
    let outcome = host.created(Vec::new());
    host.respond(outcome);
    drop(host);
    let ended = creation.ended();

    // Assert
    assert_eq!((&ended["result"], &ended["keptFileCount"]), (&json!("failed"), &json!(0)), "{ended}");
    assert!(!Path::new(&creation.path("Shop/New")).exists() && creation.is_untouched());
}

/// Covers NEWPROJ-072, NEWPROJ-098 and MCPOPTIONS-061: an agent answers a person's creation only after the host has written everything. From then on the files
/// count as written by it, and with a person's answer they do not.
#[test]
fn answer_question_when_the_files_are_there_already_should_say_whose_they_are() {
    for (is_new_solution, is_an_agents) in [(false, true), (false, false), (true, true), (true, false)] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        creation.begin_gate(false, is_new_solution).expect("the creation starts");
        let mut host = creation.creating_host().expect("the host is asked to create");
        creation.shell.change_solution_file(Ok(SOLUTION));
        host.create();
        assert!(creation.wait_for_question().is_some(), "the unsaved edits are asked about");

        // Act
        creation.answer(if is_an_agents { AGENT } else { CommandOrigin::User }, "save");
        let ended = creation.ended();

        // Assert
        let case = format!("a new solution: {is_new_solution}, an agent's: {is_an_agents}");
        let project = PathBuf::from(host.project_file());
        let work = EvaluationWork::Project(project.clone());
        let decision = creation.shell.context.update(|app| {
            let gate = Evaluations::gate(app);
            // The host of these tests evaluates nothing, so the test says what the project is made from.
            gate.set_inputs(&project, Some(vec![project.clone()]));
            gate.decide(EvaluationCause::Rustide, work).map(drop)
        });
        assert_eq!(ended["result"], succeeded(), "case: {case}: {ended}");
        assert_eq!(decision.is_err(), is_an_agents, "case: {case}");
    }
}

/// Covers NEWPROJ-055 and NEWPROJ-089: without parameters a person gets the dialog, and an agent hears which parameter is missing. Neither creates anything.
#[test]
fn new_project_when_nothing_is_given_should_not_look_as_if_it_worked() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");

    for id in [NEW, ADD_NEW] {
        // Act
        let by_an_agent = failure(&creation.run(true, id, &[])).to_owned();
        let by_a_person = creation.run(false, id, &[]);

        // Assert
        assert_eq!(by_a_person, CommandOutcome::Completed, "case: {id}");
        assert_ne!(creation.shell.state("new-project.dialog"), Value::Null, "case: {id}");
        assert!(by_an_agent.contains("kind"), "case: {id}: {by_an_agent}");
        assert_eq!(creation.last_creation(), Value::Null, "case: {id}");
    }
}

/// Covers NEWPROJ-060 and NEWPROJ-097: a person's creation in the agent's folder keeps the kind and its steps from the agent, and the agent's own does not.
#[test]
fn creations_when_a_step_was_left_out_should_tell_an_agent_only_about_its_own() {
    for is_an_agents in [false, true] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        creation.begin_gate(is_an_agents, false).expect("the creation starts");
        let mut host = creation.creating_host().expect("the host is asked to create");

        // Act
        host.plan_honestly();
        host.write();
        let outcome = host.created(vec![LeftOutStep { description: Some("Runs setup.cmd".to_owned()), instructions: None }]);
        host.respond(outcome);
        drop(host);
        let ended = creation.ended();

        // Assert
        let read = last_of(&creation.shell.state_for_an_agent(CREATIONS));
        assert_eq!(ended["result"], succeeded(), "case: an agent's: {is_an_agents}: {ended}");
        assert_eq!(read["leftOutSteps"].as_array().map(Vec::len), Some(usize::from(is_an_agents)), "case: an agent's: {is_an_agents}: {read}");
        assert_eq!(read["kind"].is_null(), !is_an_agents, "case: an agent's: {is_an_agents}: {read}");
    }
}
