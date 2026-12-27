//! Integration tests for comparing two files of the user (COMPARE-011, COMPARE-012, COMPARE-066, COMPARE-104, COMPARE-105).

use std::{fs, path::Path};

use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor_view::MAXIMUM_COMPARED_BYTES;
use rustide_testkit::link_folder;
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, OUTSIDE_REFUSAL, StateRegistry};
use serde_json::{Value, json};

use crate::{comparison_document::status, editor_fixture::EditorFixture};

/// The command.
const COMPARE_FILES: &str = "comparison.compare-files";

/// An agent that may use the folders that a test gives it.
const AGENT: AgentConnectionId = AgentConnectionId::new(1);

/// Compares the files at `left` and `right` for the user.
fn compare_files(fixture: &EditorFixture, left: &Path, right: &Path) -> CommandOutcome {
    let outcome = fixture.run(COMPARE_FILES, &[("leftPath", &left.to_string_lossy()), ("rightPath", &right.to_string_lossy())]);
    fixture.wait_for_structure();
    outcome
}

/// Compares the files at `left` and `right` for [`AGENT`].
fn compare_files_as_the_agent(fixture: &EditorFixture, left: &Path, right: &Path) -> CommandOutcome {
    let arguments = CommandArguments::default().with("leftPath", left.to_string_lossy()).with("rightPath", right.to_string_lossy());
    let outcome = fixture.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(AGENT)), |agent_app| {
            CommandDispatcher::run(CommandId::new(COMPARE_FILES), &arguments, agent_app)
        })
    });
    fixture.wait_for_structure();
    outcome
}

/// Returns the state `name` as the user reads it.
fn read(fixture: &EditorFixture, name: &str) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, name)).unwrap_or_default()
}

/// Covers COMPARE-011, COMPARE-012 and COMPARE-066: the first file is at the left and cannot be edited, the second one can.
#[test]
fn compare_files_when_run_should_show_both_files() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let left = fixture.file("Old.cs", "one\ntwo").expect("the file can be written");
    let right = fixture.file("New.cs", "one\nother").expect("the file can be written");

    // Act
    let outcome = compare_files(&fixture, &left, &right);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let state = read(&fixture, "comparison.active");
    let side = |name: &str| ["name", "path", "version", "canEdit"].map(|field| state.get(name).and_then(|side| side.get(field)).cloned().unwrap_or_default());
    assert_eq!(side("left"), [json!("Old.cs"), json!(left.to_string_lossy()), Value::Null, json!(false)]);
    assert_eq!(side("right"), [json!("New.cs"), json!(right.to_string_lossy()), Value::Null, json!(true)]);
    assert_eq!(state.get("differenceCount"), Some(&json!(1)));
    let entry = fixture.context.read(|app| fixture.documents.read(app).active().cloned()).expect("the comparison has a tab");
    assert_eq!(fixture.context.read(|app| entry.title(app)), "Compare - Old.cs vs. New.cs");
}

/// Covers COMPARE-013 and COMPARE-066: the same two files again have the tab that is there, with the text that the left one has now.
#[test]
fn compare_files_when_they_are_compared_already_should_read_the_left_one_again() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let left = fixture.file("Old.cs", "one\ntwo").expect("the file can be written");
    let right = fixture.file("New.cs", "one\nother").expect("the file can be written");
    let tab_count = || fixture.context.read(|app| fixture.documents.read(app).documents().len());
    assert_eq!(compare_files(&fixture, &left, &right), CommandOutcome::Completed);
    let before = tab_count();
    fs::write(&left, "one\nother").expect("the file can be written");

    // Act
    let outcome = compare_files(&fixture, &left, &right);

    // Assert
    assert_eq!((outcome, tab_count()), (CommandOutcome::Completed, before));
    assert_eq!(read(&fixture, "comparison.active").get("differenceCount"), Some(&json!(0)));
}

/// Covers COMPARE-066: what cannot be compared is refused with the reason, and no tab opens.
#[test]
fn compare_files_when_a_file_cannot_be_compared_should_say_why() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let file = fixture.file("Only.cs", "one").expect("the file can be written");
    let gone = file.with_file_name("Gone.cs");

    // Act
    let same = compare_files(&fixture, &file, &file);
    let relative = compare_files(&fixture, Path::new("Only.cs"), &file);
    let missing = compare_files(&fixture, &gone, &file);

    // Assert
    assert!(matches!(&same, CommandOutcome::Failed { message } if message.contains("the same file")), "{same:?}");
    assert!(matches!(&relative, CommandOutcome::Failed { message } if message.contains("full path")), "{relative:?}");
    assert_eq!(missing, CommandOutcome::Completed, "the disk is looked at in the background");
    assert!(status(&fixture).contains("Gone.cs"), "{}", status(&fixture));
    assert_eq!(read(&fixture, "comparison.active"), Value::Null);
}

/// Covers COMPARE-066: a file is not compared with itself either when one of the paths comes to it through a link, which is looked up in the background.
#[test]
fn compare_files_when_a_link_leads_to_the_same_file_should_say_so() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let seed = fixture.file("Seed.cs", "one").expect("the file can be written");
    let [folder, link] = ["Folder", "Link"].map(|name| seed.with_file_name(name));
    fs::create_dir_all(&folder).expect("the folder can be made");
    fs::write(folder.join("Same.cs"), "one").expect("the file can be written");
    fs::write(folder.join("Other.cs"), "two").expect("the file can be written");
    link_folder(&folder, &link).expect("a link can be made");

    // Act
    let outcome = compare_files(&fixture, &link.join("Same.cs"), &folder.join("Same.cs"));
    let told = status(&fixture);
    let shown = read(&fixture, "comparison.active");
    compare_files(&fixture, &link.join("Same.cs"), &folder.join("Other.cs"));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed, "the disk is looked at in the background");
    assert!(told.contains("the same file"), "{told}");
    assert_eq!(shown, Value::Null);
    assert_eq!(read(&fixture, "comparison.active").get("differenceCount"), Some(&json!(1)), "another file behind the link is compared");
}

/// Covers COMPARE-062 and COMPARE-066: a left file without a text, or with more than 16 MiB, is told in place of its text, and both are compared byte by byte.
#[test]
fn compare_files_when_the_left_file_has_no_text_to_show_should_compare_them_as_a_whole() {
    let large = vec![b'x'; MAXIMUM_COMPARED_BYTES.saturating_add(1)];
    let cases = [
        ("no text", b"\xFF\x00\x01".to_vec(), b"\xFF\x00\x01".to_vec(), "The versions are the same.", "UTF-8"),
        ("the last byte", b"\xFF\x00\x01".to_vec(), b"\xFF\x00\x02".to_vec(), "The versions differ.", "UTF-8"),
        ("the length", b"\xFF\x00\x01".to_vec(), b"\xFF\x00\x01\x02".to_vec(), "The versions differ.", "UTF-8"),
        ("too large", large, b"one".to_vec(), "The versions differ.", "16 MiB"),
    ];
    for (case, earlier, now, expected, reason) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let left = fixture.file("Old.cs", &earlier).expect("the file can be written");
        let right = fixture.file("New.cs", &now).expect("the file can be written");

        // Act
        let outcome = compare_files(&fixture, &left, &right);

        // Assert
        let state = read(&fixture, "comparison.active");
        let without = &state["left"]["withoutText"];
        assert_eq!((outcome, &state["message"]), (CommandOutcome::Completed, &json!(expected)), "case: {case}, {state}");
        assert_eq!(without["size"], json!(earlier.len()), "case: {case}, {state}");
        assert!(without["reason"].as_str().is_some_and(|text| text.contains(reason)) && without["date"].is_u64(), "case: {case}, {state}");
    }
}

/// Covers COMPARE-104 and COMPARE-105: an agent compares files of its folders, and is refused with the sentence of the closed place when one is outside.
#[test]
fn compare_files_when_an_agent_asks_should_stay_in_its_folders() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let inside = fixture.file("Inside.cs", "one").expect("the file can be written");
    let other = fixture.file("Other.cs", "two").expect("the file can be written");
    let elsewhere = tempfile::tempdir().expect("a temporary folder can be created");
    let outside = elsewhere.path().join("Outside.cs");
    fs::write(&outside, "one").expect("the file can be written");
    let folder = FolderPlace::new(inside.parent().expect("the file is in a folder")).follow();
    fixture.context.update(|app| AgentFolders::give(app, AGENT, vec![folder]));

    // Act
    let refused = [(&outside, &inside), (&inside, &outside), (&outside, &outside)].map(|(left, right)| compare_files_as_the_agent(&fixture, left, right));
    let nothing_open = read(&fixture, "comparison.active");
    let allowed = compare_files_as_the_agent(&fixture, &inside, &other);

    // Assert
    for outcome in refused {
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message == OUTSIDE_REFUSAL), "{outcome:?}");
    }
    assert_eq!(nothing_open, Value::Null);
    assert_eq!(allowed, CommandOutcome::Completed);
    assert_eq!(read(&fixture, "comparison.active").get("differenceCount"), Some(&json!(1)));
}

/// Covers COMPARE-105: the tab of a comparison that the user opened does not tell an agent the name of a file outside its folders.
#[test]
fn title_when_the_left_file_is_closed_to_the_agent_should_not_name_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let inside = fixture.file("Inside.cs", "one").expect("the file can be written");
    let elsewhere = tempfile::tempdir().expect("a temporary folder can be created");
    let outside = elsewhere.path().join("Outside.cs");
    fs::write(&outside, "one").expect("the file can be written");
    let folder = FolderPlace::new(inside.parent().expect("the file is in a folder")).follow();
    fixture.context.update(|app| AgentFolders::give(app, AGENT, vec![folder]));
    assert_eq!(compare_files(&fixture, &outside, &inside), CommandOutcome::Completed);
    let entry = fixture.context.read(|app| fixture.documents.read(app).active().cloned()).expect("the comparison has a tab");

    // Act
    let told = fixture.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(AGENT)), |agent_app| entry.title(agent_app)));

    // Assert
    assert!(!told.contains("Outside"), "{told}");
    assert!(fixture.context.read(|app| entry.title(app)).contains("Outside"));
}
