//! Integration tests for Insert File As Text (specs/shell/menu-bar.md, MENUBAR-065 to MENUBAR-069).

use std::{
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor_view::use_inserted_file_picker;
use rustide_testkit::link_folder;
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, StatusMessage};
use serde_json::json;

use crate::{agent_operations::operation_of, editor_fixture::EditorFixture};

/// The command.
const INSERT: &str = "edit.insert-file-as-text";

/// The most bytes that a file can have.
const MOST_BYTES: usize = 10 * 1024 * 1024;

/// The agent that runs the command.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(1)));

/// Returns a shell with the document `Notes.txt` that holds `text`, and the file `Insert.txt` that holds `bytes`.
///
/// # Errors
///
/// Returns why a file could not be written or opened.
fn opened(text: &str, bytes: impl AsRef<[u8]>) -> Result<(EditorFixture, PathBuf), String> {
    let fixture = EditorFixture::new()?;
    let file = fixture.file("Insert.txt", bytes)?;
    fixture.open("Notes.txt", text)?;
    Ok((fixture, file))
}

/// Runs the command with `file` for `origin`, without letting anything happen in the background yet.
fn begin(fixture: &EditorFixture, file: &Path, origin: CommandOrigin) -> CommandOutcome {
    let arguments = CommandArguments::default().with("file", file.to_string_lossy());
    fixture.context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| CommandDispatcher::run(CommandId::new(INSERT), &arguments, origin_app)))
}

/// Selects from `anchor` to `head`.
fn select(fixture: &EditorFixture, anchor: usize, head: usize) {
    fixture.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
}

/// Returns what the status bar says.
fn status_bar(fixture: &EditorFixture) -> String {
    fixture.context.read(|app| StatusMessage::text(app).to_string())
}

/// Covers MENUBAR-066: the text goes in at the caret or in place of the selection, with the line endings of the document, as one step to undo, and the caret
/// stands behind it.
#[test]
fn insert_file_as_text_when_the_file_is_read_should_put_its_text_in_as_one_step() {
    let cases = [
        ("a caret", "one\r\ntwo", (3, 3), "x\ny", "onex\r\ny\r\ntwo", 7),
        ("a selection", "one two\n", (0, 3), "x\r\ny", "x\ny two\n", 3),
        ("a selection made backwards", "one two", (3, 0), "x", "x two", 1),
        ("an empty file", "one two", (0, 3), "", " two", 0),
    ];
    for (case, text, (anchor, head), inserted, expected, caret) in cases {
        // Arrange
        let (fixture, file) = opened(text, inserted).expect("the files are there");
        select(&fixture, anchor, head);

        // Act
        let outcome = fixture.run(INSERT, &[("file", &file.to_string_lossy())]);

        // Assert
        let (after, selection) = (fixture.text(), fixture.selection());
        fixture.run("edit.undo", &[]);
        assert_eq!((outcome, after.as_str(), selection), (CommandOutcome::Completed, expected, (caret, caret)), "case: {case}");
        assert_eq!(fixture.text(), text, "case: {case}");
    }
}

/// Covers MENUBAR-066: with several carets the text goes in at the primary one only.
#[test]
fn insert_file_as_text_when_there_are_several_carets_should_insert_once() {
    // Arrange
    let (fixture, file) = opened("one\ntwo", "X").expect("the files are there");
    select(&fixture, 0, 0);
    fixture.run("edit.insert-caret", &[("anchor", "4"), ("head", "4")]);

    // Act
    fixture.run(INSERT, &[("file", &file.to_string_lossy())]);

    // Assert
    assert_eq!(fixture.text().matches('X').count(), 1, "{}", fixture.text());
}

/// Covers MENUBAR-066: the encoding is found as when the file is opened, and the byte order mark is no part of the text.
#[test]
fn insert_file_as_text_when_the_file_has_another_encoding_should_find_it() {
    for bytes in [vec![0xEF, 0xBB, 0xBF, b'h', 0xC3, 0xA9], vec![0xFF, 0xFE, b'h', 0, 0xE9, 0], vec![b'h', 0xC3, 0xA9]] {
        // Arrange
        let (fixture, file) = opened("", &bytes).expect("the files are there");

        // Act
        fixture.run(INSERT, &[("file", &file.to_string_lossy())]);

        // Assert
        assert_eq!(fixture.text(), "h\u{e9}", "case: {bytes:?}");
    }
}

/// Covers MENUBAR-067: what is typed while the file is read stays, and the text goes to the place where the selection was. A caret that was moved stays.
#[test]
fn insert_file_as_text_when_the_document_is_edited_meanwhile_should_move_the_place_along() {
    // Arrange
    let (fixture, file) = opened("one two", "FILE").expect("the files are there");
    select(&fixture, 4, 7);

    // Act
    begin(&fixture, &file, CommandOrigin::User);
    fixture.context.update(|app| {
        for (id, arguments) in [
            ("editor.set-selection", CommandArguments::default().with("anchor", "0").with("head", "0")),
            ("editor.insert-text", CommandArguments::default().with("text", ">>")),
        ] {
            CommandDispatcher::run(CommandId::new(id), &arguments, app);
        }
    });
    let before = fixture.text();
    fixture.settle();

    // Assert
    assert_eq!((before.as_str(), fixture.text().as_str()), (">>one two", ">>one FILE"));
    assert_eq!(fixture.selection(), (2, 2));
}

/// Covers MENUBAR-067: when the document has closed meanwhile, nothing is inserted and the status bar says why.
#[test]
fn insert_file_as_text_when_the_document_closes_meanwhile_should_say_so() {
    // Arrange
    let (fixture, file) = opened("one", "FILE").expect("the files are there");

    // Act
    begin(&fixture, &file, CommandOrigin::User);
    fixture.context.update(|app| CommandDispatcher::run(CommandId::new("window.close-document"), &CommandArguments::default(), app));
    fixture.settle();

    // Assert
    let told = status_bar(&fixture);
    assert!(told.contains("Insert.txt") && told.contains("was closed"), "{told}");
}

/// Covers MENUBAR-068: a file that is no text, too large, missing or a folder changes nothing, and the status bar names it and the reason.
#[test]
fn insert_file_as_text_when_the_file_cannot_be_inserted_should_say_why() {
    let cases: [(&str, Option<Vec<u8>>, &str); 4] = [
        ("no text", Some(vec![0x89, b'P', b'N', b'G', 0xFF]), ""),
        ("too large", Some(vec![b'a'; MOST_BYTES + 1]), "more than"),
        ("missing", None, ""),
        ("empty at a caret", Some(Vec::new()), "empty"),
    ];
    for (case, bytes, reason) in cases {
        // Arrange
        let (fixture, file) = opened("one", bytes.as_deref().unwrap_or_default()).expect("the files are there");
        if bytes.is_none() {
            fs::remove_file(&file).expect("the file can be removed");
        }

        // Act
        fixture.run(INSERT, &[("file", &file.to_string_lossy())]);

        // Assert
        let told = status_bar(&fixture);
        assert!(told.contains("Insert.txt was not inserted: ") && told.contains(reason), "case: {case}: {told}");
        assert_eq!(fixture.text(), "one", "case: {case}");
    }
}

/// Covers MENUBAR-068: a folder is no file.
#[test]
fn insert_file_as_text_when_a_folder_is_named_should_say_why() {
    // Arrange
    let (fixture, file) = opened("one", "FILE").expect("the files are there");
    let folder = file.with_file_name("Folder");
    fs::create_dir_all(&folder).expect("the folder can be made");

    // Act
    fixture.run(INSERT, &[("file", &folder.to_string_lossy())]);

    // Assert
    assert!(status_bar(&fixture).contains("it is not a file"), "{}", status_bar(&fixture));
    assert_eq!(fixture.text(), "one");
}

/// Covers MENUBAR-065: the picker of the application is asked for the file; when nothing is chosen, nothing changes, and without a picker the command says so.
#[test]
fn insert_file_as_text_when_no_file_is_named_should_ask_the_picker() {
    for (case, chooses, expected) in [("no picker", None, "one"), ("canceled", Some(false), "one"), ("chosen", Some(true), "FILEone")] {
        // Arrange
        let (fixture, file) = opened("one", "FILE").expect("the files are there");
        select(&fixture, 0, 0);
        if let Some(is_chosen) = chooses {
            fixture.context.update(|app| {
                use_inserted_file_picker(
                    app,
                    Rc::new(move |picker_app, take| {
                        if is_chosen {
                            take(file.clone(), picker_app).expect("the file can be taken");
                        }
                    }),
                );
            });
        }

        // Act
        // What is chosen comes after the command has returned, as from a dialog, or at once.
        let outcome = fixture.run(INSERT, &[]);

        // Assert
        assert_eq!(matches!(outcome, CommandOutcome::Failed { .. }), chooses.is_none(), "case: {case}: {outcome:?}");
        assert_eq!(fixture.text(), expected, "case: {case}");
    }
}

/// Covers MENUBAR-065: the path has to be absolute, and a document has to be open.
#[test]
fn insert_file_as_text_when_it_cannot_begin_should_say_why() {
    // Arrange
    let (fixture, file) = opened("one", "FILE").expect("the files are there");

    // Act
    let relative = fixture.run(INSERT, &[("file", "Insert.txt")]);
    fixture.run("window.close-document", &[]);
    let without_document = fixture.run(INSERT, &[("file", &file.to_string_lossy())]);

    // Assert
    assert!(matches!(&relative, CommandOutcome::Failed { message } if message.contains("absolute")), "{relative:?}");
    assert!(matches!(&without_document, CommandOutcome::Failed { .. }), "{without_document:?}");
}

/// Covers MENUBAR-069 and AGENTS.md rule 63: an agent inserts a file of its folder and reads how that ended, and gets none from outside, also not through a
/// link, nor without a path.
#[test]
fn insert_file_as_text_when_an_agent_runs_it_should_stay_in_its_folders() {
    // Arrange
    let (fixture, file) = opened("one", "FILE").expect("the files are there");
    select(&fixture, 0, 0);
    let folder = file.with_file_name("");
    let outside = tempfile::tempdir().expect("a temporary folder can be created");
    let secret = outside.path().join("Secret.txt");
    fs::write(&secret, "hunter2").expect("the file can be written");
    let link = folder.join("Link");
    link_folder(outside.path(), &link).expect("the link can be made");
    fixture.context.update(|app| AgentFolders::give(app, AgentConnectionId::new(1), vec![FolderPlace::new(&folder).follow()]));

    // Act
    let by_name = begin(&fixture, &secret, AGENT);
    let through_link = begin(&fixture, &link.join("Secret.txt"), AGENT);
    fixture.settle();
    let without_path = fixture.context.update(|app| {
        CommandDispatcher::run_for(app, AGENT, |agent_app| CommandDispatcher::run(CommandId::new(INSERT), &CommandArguments::default(), agent_app))
    });
    let after_refusals = fixture.text();
    let inside = begin(&fixture, &file, AGENT);
    fixture.settle();

    // Assert
    assert!(matches!(by_name, CommandOutcome::Failed { .. }) && matches!(without_path, CommandOutcome::Failed { .. }), "{by_name:?}, {without_path:?}");
    assert_eq!(operation_of(&fixture, AGENT, &through_link).get("status"), Some(&json!("failed")), "{through_link:?}");
    assert_eq!(operation_of(&fixture, AGENT, &inside).get("status"), Some(&json!("finished")), "{inside:?}");
    assert_eq!((after_refusals.as_str(), fixture.text().as_str()), ("one", "FILEone"));
}
