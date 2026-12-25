//! Integration tests for a text document that is saved to another file (specs/shell/file-commands.md, FILECMD-048 to FILECMD-051). gpui's test platform
//! answers the save dialog, so none opens.

use std::{fs, path::Path, sync::Arc};

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_editor_view::EditorView;
use rustide_language::fixtures::FakeLanguageService;
use rustide_syntax::{Classification, fixtures::FakeClassifier};
use rustide_user_interface::{CommandDispatcher, DocumentEntry, StateRegistry};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{peeking_fixture_on, run_peek},
    peek_definition_followed_text::inside,
};

/// File > Save As.
const SAVE_AS: &str = "file.save-as";

/// Saves the active document to `path`, which the user chooses in the dialog.
fn save_as(fixture: &EditorFixture, path: &Path) {
    fixture.run(SAVE_AS, &[]);
    fixture.context.simulate_new_path_selection(|_| Some(path.to_path_buf()));
    fixture.context.run_until_parked();
}

/// Returns the message in the status bar.
fn status(fixture: &EditorFixture) -> String {
    fixture.context.read(|app| StateRegistry::read(app, "shell.status-bar")).unwrap_or_default().to_string()
}

/// Covers FILECMD-048 and FILECMD-049: the new file has the text as the document writes it, the old one stays as it was, and the document goes on with its
/// caret and its steps to undo.
#[test]
fn save_as_when_the_text_was_changed_should_write_only_the_new_file_and_keep_the_steps() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let old = fixture.open("a.txt", "\u{feff}one\r\ntwo\r\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "3"), ("head", "3")]);
    fixture.run("editor.insert-text", &[("text", "!")]);
    let selection = fixture.selection();
    let new = old.with_file_name("b.txt");

    // Act
    save_as(&fixture, &new);
    let saved = fixture.state();
    fixture.run("edit.undo", &[]);
    let undone = fixture.state();
    fixture.run("file.save", &[]);

    // Assert
    assert_eq!(fs::read_to_string(&old).expect("the old file is there"), "\u{feff}one\r\ntwo\r\n");
    assert_eq!(fixture.active_path(), Some(new.to_string_lossy().into_owned()));
    assert_eq!((&saved["path"], &saved["isModified"], selection), (&json!(new.to_string_lossy()), &json!(false), (4, 4)));
    assert_eq!((&undone["isModified"], undone["text"].as_str().map(|text| text.contains('!'))), (&json!(true), Some(false)));
    assert_eq!(fs::read_to_string(&new).expect("the new file is there"), "\u{feff}one\r\ntwo\r\n", "the next save goes there too");
}

/// Covers FILECMD-048: the new file holds the changed text in the encoding and with the line endings of the document, in place of what was there.
#[test]
fn save_as_when_a_file_is_replaced_should_write_the_changed_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let new = fixture.file("b.txt", "something else").expect("the file can be written");
    fixture.open("a.txt", "\u{feff}one\r\ntwo\r\n").expect("the file opens");
    fixture.run("editor.insert-text", &[("text", "x\n")]);

    // Act
    save_as(&fixture, &new);

    // Assert
    assert_eq!(fs::read_to_string(&new).expect("the new file is there"), "\u{feff}x\r\none\r\ntwo\r\n");
    assert_eq!(fixture.state()["isModified"], json!(false));
}

/// Covers FILECMD-049: the ending of the new name decides the language, in both directions, and nothing of the language before stays.
#[test]
fn save_as_when_the_ending_is_another_should_change_the_language() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (classifier, service) = (Arc::new(FakeClassifier::default()), Arc::new(FakeLanguageService::default()));
    classifier.classify_word("class", Classification::KEYWORD);
    service.classify_word("Cart", Classification::TYPE_CLASS);
    fixture.classify_csharp_semantically_with(&service);
    fixture.classify_csharp_with(&classifier);
    let old = fixture.open("a.txt", "class Cart\n{\n}\n").expect("the file opens");
    let look = || {
        fixture.wait_for_structure();
        fixture.wait_for_whole_semantic_classification(&service);
        let state = fixture.state();
        let spans = state["classifiedLines"].as_array().map_or(0, Vec::len);
        (spans > 0, state["regions"].as_array().is_some_and(|regions| !regions.is_empty()))
    };
    let as_text = look();
    let code = old.with_file_name("b.cs");

    // Act
    save_as(&fixture, &code);
    let as_code = look();
    let opened: Vec<_> = service.opened_documents().into_iter().map(|(path, _)| path).collect();
    save_as(&fixture, &old.with_file_name("c.txt"));
    let as_text_again = look();

    // Assert
    assert_eq!((as_text, as_code.0, as_text_again), ((false, false), true, (false, false)));
    assert_eq!(opened, [code]);
}

/// Covers FILECMD-050: what cannot be written changes neither the document nor the disk, and the status bar says why.
#[test]
fn save_as_when_the_file_cannot_be_written_should_change_nothing() {
    for case in ["no folder", "a folder", "write-protected"] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let old = fixture.open("a.txt", "one").expect("the file opens");
        fixture.run("editor.insert-text", &[("text", "x")]);
        let new = match case {
            "no folder" => old.with_file_name("missing").join("b.txt"),
            "a folder" => old.with_file_name("folder"),
            _ => fixture.file("protected.txt", "theirs").expect("the file can be written"),
        };
        if case == "a folder" {
            fs::create_dir_all(&new).expect("the folder can be made");
        }
        set_write_protected(&new, case == "write-protected");

        // Act
        save_as(&fixture, &new);

        // Assert
        let state = fixture.state();
        assert_eq!((&state["path"], &state["isModified"]), (&json!(old.to_string_lossy()), &json!(true)), "case: {case}");
        assert!(status(&fixture).contains("could not be saved"), "case: {case}, shown: {}", status(&fixture));
        assert!(!old.with_file_name("missing").exists(), "case: {case}");
        if case == "write-protected" {
            assert_eq!(fs::read_to_string(&new).expect("the file is there"), "theirs");
        }
        set_write_protected(&new, false);
    }
}

/// Covers FILECMD-050 and FILECMD-052 for a person: a name of no ordinary file is refused, the document keeps its change, and nothing stays of the save, also
/// where the document is empty, since a device seems to hold what an empty document does. Other systems have no such names.
#[test]
fn save_as_when_a_person_names_no_ordinary_file_should_change_nothing_and_leave_nothing() {
    let names = if cfg!(windows) { vec!["NUL", "nul.txt", "a.txt:hidden", "new.txt:hidden"] } else { Vec::new() };
    for name in names {
        for text in ["one", ""] {
            // Arrange
            let fixture = EditorFixture::new().expect("the shell can be set up");
            let old = fixture.open("a.txt", text).expect("the file opens");
            let files = || fs::read_dir(old.with_file_name("")).map_or(0, Iterator::count);
            let before = (files(), fixture.state()["path"].clone());

            // Act
            save_as(&fixture, &old.with_file_name(name));

            // Assert
            let case = format!("{name}, {text:?}, shown: {}", status(&fixture));
            assert_eq!((files(), fixture.state()["path"].clone()), before, "{case}");
            assert_eq!(fs::read_to_string(&old).ok().as_deref(), Some(text), "{case}");
            assert!(fs::read(old.with_file_name("a.txt:hidden")).is_err(), "{case}");
            assert!(status(&fixture).contains("could not be saved"), "{case}");
        }
    }
}

/// Makes the file at `path`, if there is one, write-protected or not.
#[expect(clippy::expect_used, reason = "a protection that cannot be changed must fail the test")]
fn set_write_protected(path: &Path, is_protected: bool) {
    let Ok(metadata) = fs::metadata(path) else { return };
    let mut permissions = metadata.permissions();
    permissions.set_readonly(is_protected);
    fs::set_permissions(path, permissions).expect("the protection can be changed");
}

/// Covers FILECMD-049 with OUTSIDE-040: from then on the new file is the one that another program must not have changed, and the old one does not count.
#[test]
fn save_when_another_program_changed_a_file_after_save_as_should_ask_only_about_the_new_one() {
    for (changed, is_asked) in [("a.txt", false), ("b.txt", true)] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let old = fixture.open("a.txt", "one").expect("the file opens");
        let new = old.with_file_name("b.txt");
        save_as(&fixture, &new);
        fixture.run("editor.insert-text", &[("text", "x")]);
        fixture.file(changed, "theirs").expect("the file can be written");

        // Act
        fixture.run("file.save", &[]);

        // Assert
        let question = fixture.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or(Value::Null);
        assert_eq!(!question["id"].is_null(), is_asked, "changed: {changed}, {question}");
        let expected = if is_asked { "theirs" } else { "xone" };
        assert_eq!(fs::read_to_string(&new).expect("the file is there"), expected, "changed: {changed}");
    }
}

/// Covers FILECMD-049: a save of the old file that was started meanwhile does not make the document that of the old file again.
#[test]
fn save_when_the_document_becomes_that_of_another_file_meanwhile_should_leave_it_there() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let old = fixture.open("a.txt", "one").expect("the file opens");
    fixture.run("editor.insert-text", &[("text", "x")]);
    let new = old.with_file_name("b.txt");

    // Act
    fixture.context.update(|app| {
        CommandDispatcher::run(CommandId::new(SAVE_AS), &CommandArguments::default().with("path", new.to_string_lossy()), app);
        CommandDispatcher::run(CommandId::new("file.save"), &CommandArguments::default(), app);
    });
    fixture.context.run_until_parked();
    let is_modified = fixture.state()["isModified"].clone();
    fixture.run("editor.insert-text", &[("text", "y")]);
    fixture.run("file.save", &[]);

    // Assert
    assert_eq!((fixture.active_path(), is_modified), (Some(new.to_string_lossy().into_owned()), json!(false)));
    assert_eq!(fs::read_to_string(&new).expect("the file is there"), "xyone");
}

/// Covers FILECMD-051: a new document is that of the chosen file, with the name of that.
#[test]
fn save_when_the_document_is_new_should_make_it_that_of_the_chosen_file() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let new = fixture.file("folder.txt", "").expect("the file can be written").with_file_name("named.txt");
    fixture.context.update(|app| {
        let view = EditorView::open_new("new-documents/New 1.txt".into(), "New 1.txt".into(), app);
        let entry = DocumentEntry::new(&view, app);
        fixture.documents.update(app, |well, context| well.open(entry, context));
    });
    fixture.run("editor.insert-text", &[("text", "x")]);

    // Act
    let outcome = fixture.run("file.save", &[]);
    fixture.context.simulate_new_path_selection(|_| Some(new.clone()));
    fixture.context.run_until_parked();

    // Assert
    assert_eq!((outcome, fs::read_to_string(&new).ok().as_deref()), (CommandOutcome::Completed, Some("x")));
    let document = fixture.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default()["documents"][0].clone();
    assert_eq!((&document["title"], &document["isFile"], &document["isDirty"]), (&json!("named.txt"), &json!(true), &json!(false)));
}

/// Covers FILECMD-049 with PEEK-006: a peek view on the old file reads that again, since the document that it showed is about another file now, and one on
/// the new file shows the document.
#[test]
fn save_as_when_peek_views_show_the_files_should_give_each_the_text_of_its_file() {
    for is_on_new_file in [false, true] {
        // Arrange
        let (fixture, service, target) = peeking_fixture_on("class Use { Target target; }\n").expect("the fixture can be set up");
        let user = fixture.active_path().expect("a document is active");
        let other = fixture.file("Other.cs", "\n\nclass xTarget {\n}\n").expect("the file can be written");
        let shown = if is_on_new_file { &other } else { &target };
        fixture.run("file.open-file", &[("path", &shown.to_string_lossy())]);
        if !is_on_new_file {
            // Where the name of the class begins.
            fixture.run("editor.set-selection", &[("anchor", "25"), ("head", "25")]);
            fixture.run("editor.insert-text", &[("text", "x")]);
        }
        fixture.run("file.open-file", &[("path", &user)]);
        run_peek(&fixture);
        let before = inside(&fixture)["textFrom"].clone();
        fixture.run("file.open-file", &[("path", &shown.to_string_lossy())]);

        // Act
        save_as(&fixture, &if is_on_new_file { target.clone() } else { target.with_file_name("Renamed.cs") });
        fixture.run("file.open-file", &[("path", &user)]);
        fixture.settle();

        // Assert
        let after = inside(&fixture);
        let (from_before, from_after) = if is_on_new_file { ("file", "document") } else { ("document", "file") };
        assert_eq!((&before, &after["textFrom"], &after["status"]), (&json!(from_before), &json!(from_after), &json!("ready")), "{after}");
        let is_changed_text = after["visibleText"].as_str().is_some_and(|text| text.contains("xTarget"));
        assert_eq!(is_changed_text, is_on_new_file, "{after}");
        let opened = service.opened_documents();
        let of_file = opened.iter().enumerate().filter(|(number, (path, _))| *path == target && !service.is_closed(*number)).count();
        assert_eq!(of_file, 1, "the language service sees one document of the file");
    }
}
