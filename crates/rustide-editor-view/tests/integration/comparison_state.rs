//! Integration tests for the state `comparison.active` (COMPARE-101) and for who is told it (COMPARE-105).

use gpui::{App, Entity, Task};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile, EarlierText, SameVersionCheck, VersionWithoutText};
use rustide_text::TextEncoding;
use rustide_user_interface::{AgentFolders, CommandDispatcher, DocumentEntry, FolderPlace, GIT_FOLDER_REFUSAL, OUTSIDE_REFUSAL, StateRegistry};
use rustide_workspace::TextFile;
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// The state with the active comparison.
const ACTIVE: &str = "comparison.active";

/// The agent that may use the folder of the files.
const AGENT: AgentConnectionId = AgentConnectionId::new(1);

/// An agent that may use no folder until a test gives it one.
const OTHER_AGENT: AgentConnectionId = AgentConnectionId::new(2);

/// Opens the comparison of `earlier` with a file that has the text `now`, whose folder [`AGENT`] may use, and lets the differences be found.
///
/// # Errors
///
/// Returns why there is no such tab.
fn compare(fixture: &EditorFixture, earlier: &str, now: &str) -> Result<(), String> {
    compare_file(fixture, "Earlier.cs", earlier, now)
}

/// Does what [`compare`] does with an earlier version that had the path `earlier_name` in the same folder.
///
/// # Errors
///
/// Returns why there is no such tab.
fn compare_file(fixture: &EditorFixture, earlier_name: &str, earlier: &str, now: &str) -> Result<(), String> {
    let file = fixture.file("Sample.cs", now)?;
    let folder = FolderPlace::new(file.parent().ok_or("the file has no folder")?).follow();
    let comparison = ComparisonWithFile {
        earlier_path: file.with_file_name(earlier_name),
        file,
        earlier_version: "a1b2c3d4".into(),
        earlier_text: TextFile { text: earlier.to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
        version: "Working tree".into(),
    };
    fixture.context.update(|app| {
        AgentFolders::give(app, AGENT, vec![folder]);
        comparison.open(app)
    })?;
    fixture.wait_for_structure();
    Ok(())
}

/// Returns the state as a person sees it.
fn read(fixture: &EditorFixture) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, ACTIVE)).unwrap_or_default()
}

/// Returns the state as [`AGENT`] reads it.
fn read_as_the_agent(fixture: &EditorFixture) -> Value {
    read_as(fixture, AGENT)
}

/// Returns the state as `agent` reads it.
fn read_as(fixture: &EditorFixture, agent: AgentConnectionId) -> Value {
    fixture
        .context
        .update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(agent)), |agent_app| StateRegistry::read(agent_app, ACTIVE)))
        .unwrap_or_default()
}

/// Starts what is done in the background before `agent` reads the state.
fn prepare_as(fixture: &EditorFixture, agent: AgentConnectionId) -> Task<()> {
    fixture.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(agent)), |agent_app| StateRegistry::prepare(agent_app, ACTIVE)))
}

/// Returns the tab of the comparison.
///
/// # Errors
///
/// Returns that the active tab shows something else.
fn active(fixture: &EditorFixture) -> Result<(DocumentEntry, Entity<ComparisonDocument>), &'static str> {
    let entry = fixture.context.read(|app| fixture.documents.read(app).active().cloned()).ok_or("no tab is open")?;
    let view = entry.view().clone().downcast().map_err(|_| "the active tab is no comparison")?;
    Ok((entry, view))
}

/// Covers COMPARE-101: what each side is, and where its caret is.
#[test]
fn read_when_a_comparison_is_active_should_describe_both_sides() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    compare(&fixture, "one\ntwo old\nthree\n", "one\ntwo new\nthree\n").expect("the comparison opens");

    // Act
    let state = read(&fixture);

    // Assert
    let of_side = |side: &str, field: &str| state.pointer(&format!("/{side}/{field}")).cloned().unwrap_or_default();
    assert_eq!((of_side("left", "name"), of_side("right", "name")), (json!("Earlier.cs"), json!("Sample.cs")), "{state}");
    assert_eq!((of_side("left", "version"), of_side("right", "version")), (json!("a1b2c3d4"), json!("Working tree")), "{state}");
    assert_eq!((of_side("left", "canEdit"), of_side("right", "canEdit")), (json!(false), json!(true)), "{state}");
    assert_eq!(of_side("right", "lineEnding"), json!("LF"), "{state}");
    assert_eq!(of_side("right", "caret").get("line"), Some(&json!(2)), "the caret is at the first difference: {state}");
    assert!(of_side("right", "snapshotVersion").is_u64(), "{state}");
    assert_eq!((state.get("keyboardSide"), state.get("currentDifference")), (Some(&json!("right")), Some(&json!(0))), "{state}");
    assert_eq!((state.get("addedLineCount"), state.get("removedLineCount")), (Some(&json!(1)), Some(&json!(1))), "{state}");
}

/// Covers COMPARE-105 and COMPARE-062: of a version without a text that is closed to it an agent reads neither the reason nor the size, nor that there is one.
#[test]
fn read_when_a_version_without_a_text_is_closed_to_an_agent_should_tell_nothing_of_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Sample.cs", "new\n").expect("the file can be written");
    let version = VersionWithoutText { reason: "secret".into(), size: Some(81_234), date: None, check: SameVersionCheck::new(|_| Some(true)) };
    let comparison = ComparisonWithFile {
        earlier_path: file.clone(),
        file,
        earlier_version: "a1b2c3d4".into(),
        earlier_text: EarlierText::NotShown(version),
        version: "Working tree".into(),
    };
    fixture.context.update(|app| comparison.open(app)).expect("the comparison opens");
    let looking = prepare_as(&fixture, OTHER_AGENT);
    fixture.wait_for_structure();

    // Act
    let state = read_as(&fixture, OTHER_AGENT);

    // Assert
    drop(looking);
    assert_eq!(state, json!({ "withheld": true }));
    let read_again = fixture.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(OTHER_AGENT)), |agent_app| {
            CommandDispatcher::run(CommandId::new("comparison.read-again"), &CommandArguments::default(), agent_app)
        })
    });
    assert!(matches!(&read_again, CommandOutcome::Failed { message } if message == OUTSIDE_REFUSAL), "{read_again:?}");
}

/// Covers COMPARE-101: a difference has its lines on both sides, with the changed words as ranges in bytes of their line.
#[test]
fn read_when_a_word_changed_should_tell_the_lines_with_the_word() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    compare(&fixture, "one\né two old\nthree\n", "one\né two new\nthree\n").expect("the comparison opens");

    // Act
    let state = read(&fixture);

    // Assert
    let word = json!([{ "start": 7, "end": 10 }]);
    let expected = json!([{
        "index": 0,
        "kind": "changed",
        "left": { "firstLine": 2, "lineCount": 1, "lines": [{ "text": "é two old", "changedWords": word }] },
        "right": { "firstLine": 2, "lineCount": 1, "lines": [{ "text": "é two new", "changedWords": word }] },
    }]);
    assert_eq!(state.get("differences"), Some(&expected), "{state}");
}

/// Covers COMPARE-101 and LONGSTATE-030: the work for one difference has a limit. It says how many lines there are, and that not all are told.
#[test]
fn read_when_a_difference_has_very_many_lines_should_tell_the_first_and_say_so() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    compare(&fixture, "", &"added\n".repeat(5_000)).expect("the comparison opens");

    // Act
    let state = read(&fixture);

    // Assert
    let difference = state.pointer("/differences/0").cloned().unwrap_or_default();
    let told_count = difference.pointer("/right/lines").and_then(Value::as_array).map_or(0, Vec::len);
    assert_eq!(difference.pointer("/right/lineCount"), Some(&json!(5_000)));
    assert!(told_count > 0 && told_count < 5_000, "{told_count} lines are told");
    assert_eq!(difference.get("isCutOff"), Some(&json!(true)));
}

/// Covers COMPARE-105: where the files lie is looked up anew for each reading of an agent. Without that look the comparison counts as closed to it.
#[test]
fn read_when_an_agent_reads_again_should_only_tell_it_after_another_look() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    compare(&fixture, "old\n", "new\n").expect("the comparison opens");
    let first = read_as_the_agent(&fixture);

    // Act
    let without_a_look = read_as_the_agent(&fixture);
    fixture.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(AGENT)), |app| StateRegistry::prepare(app, ACTIVE))).detach();
    fixture.wait_for_structure();
    let after_a_look = read_as_the_agent(&fixture);

    // Assert
    assert_eq!(first.get("differenceCount"), Some(&json!(1)), "{first}");
    assert_eq!(without_a_look, json!({ "withheld": true }));
    assert_eq!(after_a_look, first);
}

/// Covers COMPARE-105: the tab names the earlier version nowhere, because every agent can read what tabs are called.
#[test]
fn open_when_the_earlier_version_is_a_commit_should_not_have_it_in_the_name_of_the_tab() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    compare(&fixture, "old\n", "new\n").expect("the comparison opens");

    // Assert
    let (entry, _) = active(&fixture).expect("the comparison is active");
    let identifier = entry.path().display().to_string();
    assert!(!identifier.contains("a1b2c3d4") && !identifier.contains("Earlier"), "{identifier}");
}

/// Covers COMPARE-105 and GITBASE-098: an agent opens no comparison with a side in Git's own folder, whichever side it is.
#[test]
fn open_when_a_side_is_in_gits_folder_should_refuse_an_agent() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Sample.cs", "new\n").expect("the file can be written");
    let folder = file.parent().expect("the file has a folder").to_path_buf();
    let in_git = folder.join(".git").join("config");
    fixture.context.update(|app| AgentFolders::give(app, AGENT, vec![FolderPlace::new(&folder).follow()]));

    for (case, earlier_path, right) in [("the earlier path", &in_git, &file), ("the file", &file, &in_git)] {
        let comparison = ComparisonWithFile {
            earlier_path: earlier_path.clone(),
            file: right.clone(),
            earlier_version: "a1b2c3d4".into(),
            earlier_text: TextFile { text: "old\n".to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
            version: "Working tree".into(),
        };

        // Act
        let opened = fixture.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(AGENT)), |agent_app| comparison.open(agent_app)));

        // Assert
        assert_eq!(opened, Err(GIT_FOLDER_REFUSAL.to_owned()), "case: {case}");
        assert!(active(&fixture).is_err(), "case: {case}, nothing opens");
    }
}

/// Covers COMPARE-105: in a comparison that is closed to an agent every command of the comparison answers with the sentence of the closed place, before it is
/// looked at whether the command is enabled or what its arguments are. A person is told what is wrong.
#[test]
fn run_when_a_comparison_is_closed_to_an_agent_should_answer_with_the_sentence_of_the_closed_place() {
    // Arrange
    let commands = [
        ("comparison.next-difference", CommandArguments::default()),
        ("comparison.previous-difference", CommandArguments::default()),
        ("comparison.go-to-difference", CommandArguments::default()),
        ("comparison.go-to-difference", CommandArguments::default().with("index", "none")),
        ("comparison.switch-side", CommandArguments::default()),
        ("comparison.read-again", CommandArguments::default()),
        ("window.move-comparison-divider", CommandArguments::default()),
        ("window.move-comparison-divider", CommandArguments::default().with("share", "none")),
    ];
    for (earlier_name, agent, sentence) in [("Earlier.cs", OTHER_AGENT, OUTSIDE_REFUSAL), (".git/config", AGENT, GIT_FOLDER_REFUSAL)] {
        for now in ["old\n", "new\n"] {
            let fixture = EditorFixture::new().expect("the shell can be set up");
            compare_file(&fixture, earlier_name, "old\n", now).expect("a person opens the comparison");

            for (id, arguments) in &commands {
                // Act
                let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), arguments, app);
                let outcome = fixture.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(agent)), run));

                // Assert
                assert_eq!(outcome, CommandOutcome::Failed { message: sentence.to_owned() }, "case: {id} {arguments:?}, {earlier_name}, {now:?}");
            }
        }
    }
}

/// Covers COMPARE-105 and MCPOPTIONS-059: agents that read at the same time each have a look of their own, so neither uses up that of the other.
#[test]
fn read_when_two_agents_looked_before_either_reads_should_tell_both() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    compare(&fixture, "old\n", "new\n").expect("the comparison opens");
    let folder = fixture.file("Sample.cs", "new\n").expect("the file can be written").with_file_name("");
    fixture.context.update(|app| AgentFolders::give(app, OTHER_AGENT, vec![FolderPlace::new(&folder).follow()]));
    for agent in [AGENT, OTHER_AGENT] {
        prepare_as(&fixture, agent).detach();
    }
    fixture.wait_for_structure();

    // Act
    let told = [AGENT, OTHER_AGENT].map(|agent| read_as(&fixture, agent));

    // Assert
    assert!(told.iter().all(|state| state.get("differenceCount") == Some(&json!(1))), "{told:?}");
}

/// Covers COMPARE-105: a reading whose look was given up is withheld, also when another agent, or the opening of the comparison, has looked before.
#[test]
fn read_when_the_look_for_it_was_given_up_should_withhold_the_comparison() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    compare(&fixture, "old\n", "new\n").expect("the comparison opens");
    drop(prepare_as(&fixture, AGENT));
    prepare_as(&fixture, OTHER_AGENT).detach();
    fixture.wait_for_structure();

    // Act
    let state = read_as(&fixture, AGENT);

    // Assert
    assert_eq!(state, json!({ "withheld": true }));
}
