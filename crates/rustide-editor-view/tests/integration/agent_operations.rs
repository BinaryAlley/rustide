//! Integration tests for what an agent reads of its commands that act on a comparison only after a look at the disk (COMPARE-105).

use std::{error::Error, fs, path::PathBuf};

use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor_view::{AgentOperations, ComparisonWithFile};
use rustide_testkit::link_folder;
use rustide_text::TextEncoding;
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, OUTSIDE_REFUSAL, StateRegistry};
use rustide_workspace::TextFile;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::editor_fixture::EditorFixture;

/// The agent that runs the commands.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(1)));

/// Another agent, which may use the same folder.
const OTHER_AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(2)));

/// Opens a comparison with two differences of a file in the folder that is returned, which lies below that of both agents.
///
/// # Errors
///
/// Returns what could not be made.
fn compared() -> Result<(EditorFixture, PathBuf), Box<dyn Error>> {
    let fixture = EditorFixture::new()?;
    let folder = fixture.file("Seed.cs", "")?.with_file_name("");
    let lane = folder.join("Lane");
    fs::create_dir_all(&lane)?;
    let file = lane.join("Sample.cs");
    fs::write(&file, "one\ntwo new\nthree\nfour new\n")?;
    fixture.context.update(|app| {
        for connection in [1, 2] {
            AgentFolders::give(app, AgentConnectionId::new(connection), vec![FolderPlace::new(&folder).follow()]);
        }
    });
    let comparison = ComparisonWithFile {
        earlier_path: file.clone(),
        file,
        earlier_version: "a1b2c3d4".into(),
        earlier_text: TextFile { text: "one\ntwo\nthree\nfour\n".to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
        version: "Working tree".into(),
    };
    fixture.context.update(|app| comparison.open(app))?;
    fixture.wait_for_structure();
    Ok((fixture, lane))
}

/// Runs the command that goes to the second difference for `origin`, without waiting for what it leaves for later.
fn go_to_second(fixture: &EditorFixture, origin: CommandOrigin) -> CommandOutcome {
    let arguments = CommandArguments::default().with("index", "1");
    let run = |app: &mut gpui::App| CommandDispatcher::run(CommandId::new("comparison.go-to-difference"), &arguments, app);
    fixture.context.update(|app| CommandDispatcher::run_for(app, origin, run))
}

/// Returns the operation that `outcome` answered `reader` with, as that reads it now, or nothing when the command answered otherwise or the state has none
/// under that number.
pub(crate) fn operation_of(fixture: &EditorFixture, reader: CommandOrigin, outcome: &CommandOutcome) -> Value {
    let CommandOutcome::Started { operation: number } = outcome else { return Value::Null };
    let told = operations(fixture, reader);
    let found = told.as_array().and_then(|all| all.iter().find(|entry| entry.get("operation") == Some(&json!(number))));
    found.cloned().unwrap_or_default()
}

/// Returns the operations as `reader` reads them.
fn operations(fixture: &EditorFixture, reader: CommandOrigin) -> Value {
    let state = fixture.context.update(|app| CommandDispatcher::run_for(app, reader, |origin_app| StateRegistry::read(origin_app, "editor.agent-commands")));
    state.and_then(|mut told| told.get_mut("operations").map(Value::take)).unwrap_or_default()
}

/// Covers COMPARE-105: the answer to an agent is an operation that runs, and later says that it is finished. A person's command is over at once.
#[test]
fn run_when_an_agent_acts_on_a_comparison_should_tell_how_it_ended() {
    // Arrange
    let (fixture, _) = compared().expect("the comparison opens");

    // Act
    let by_person = go_to_second(&fixture, CommandOrigin::User);
    let after_person = operations(&fixture, CommandOrigin::User);
    let by_agent = go_to_second(&fixture, AGENT);

    // Assert
    let running = operations(&fixture, AGENT);
    fixture.wait_for_structure();
    assert_eq!((by_person, after_person), (CommandOutcome::Completed, json!([])));
    assert_eq!(by_agent, CommandOutcome::Started { operation: 1 });
    assert_eq!(running, json!([{ "operation": 1, "status": "running", "message": null }]));
    assert_eq!(operations(&fixture, AGENT), json!([{ "operation": 1, "status": "finished", "message": null }]));
}

/// Covers COMPARE-105: when a link has led the file outside, the operation has failed with the sentence of a file outside. Only the agent that ran the command
/// reads that, and a person.
#[test]
fn run_when_a_link_closes_the_comparison_should_tell_only_that_agent_why_it_failed() {
    // Arrange
    let (fixture, lane) = compared().expect("the comparison opens");
    let outside = TempDir::new().expect("a folder can be made");
    fs::remove_dir_all(&lane).expect("the folder is there");
    link_folder(outside.path(), &lane).expect("a link can be made");

    // Act
    let outcome = go_to_second(&fixture, AGENT);
    fixture.wait_for_structure();

    // Assert
    let failed = json!([{ "operation": 1, "status": "failed", "message": OUTSIDE_REFUSAL }]);
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert_eq!([AGENT, CommandOrigin::User].map(|reader| operations(&fixture, reader)), [failed.clone(), failed]);
    assert_eq!(operations(&fixture, OTHER_AGENT), json!([]));
}

/// Covers COMPARE-105: the last ten of each agent are kept, so that one agent takes none away from another.
#[test]
fn run_when_an_agent_runs_many_commands_should_keep_the_last_ten_of_each_agent() {
    // Arrange
    let (fixture, _) = compared().expect("the comparison opens");
    go_to_second(&fixture, OTHER_AGENT);

    // Act
    for _ in 0..12 {
        go_to_second(&fixture, AGENT);
    }
    fixture.wait_for_structure();

    // Assert
    let numbers = |reader| {
        let told = operations(&fixture, reader);
        told.as_array().map_or_default(|all| all.iter().filter_map(|entry| entry["operation"].as_u64()).collect::<Vec<_>>())
    };
    assert_eq!(numbers(OTHER_AGENT), [1]);
    assert_eq!(numbers(AGENT), (4..=13).collect::<Vec<_>>());
}

/// Covers COMPARE-105: a command that still runs is told until it is over, however many the agent runs after it.
#[test]
fn start_when_later_operations_are_over_should_keep_the_one_that_still_runs() {
    // Arrange
    let (fixture, _) = compared().expect("the comparison opens");
    let start = || fixture.context.update(|app| CommandDispatcher::run_for(app, AGENT, AgentOperations::start));
    let slow = start();

    // Act
    for _ in 0..12 {
        let quick = start();
        fixture.context.update(|app| AgentOperations::end(app, quick, Ok(())));
    }

    // Assert
    let told = operations(&fixture, AGENT);
    let entries = told.as_array().cloned().unwrap_or_default();
    assert_eq!(entries.first(), Some(&json!({ "operation": slow, "status": "running", "message": null })), "{told}");
    assert_eq!(entries.iter().filter(|entry| entry["status"] == "finished").count(), 10, "{told}");
}

/// Covers COMPARE-105: an agent that starts very many operations that never end takes no memory without end, and the last one is always told.
#[test]
fn start_when_very_many_operations_run_should_let_go_of_the_oldest() {
    // Arrange
    let (fixture, _) = compared().expect("the comparison opens");
    let start = || fixture.context.update(|app| CommandDispatcher::run_for(app, AGENT, AgentOperations::start));

    // Act
    let numbers: Vec<u64> = (0..1_000).map(|_| start()).collect();

    // Assert
    let told = operations(&fixture, AGENT);
    let entries = told.as_array().cloned().unwrap_or_default();
    assert!(entries.len() < numbers.len() / 2, "{} are kept", entries.len());
    assert_eq!(entries.last().map(|entry| entry["operation"].clone()), numbers.last().map(|number| json!(number)));
}
