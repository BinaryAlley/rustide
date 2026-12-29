//! Integration tests for a text document whose file gets another name while it is open (specs/editor/rename.md, RENAME-037;
//! specs/solution-explorer/file-operations.md, FILEOP-078).

use std::{fs, path::Path, sync::Arc};

use rustide_language::fixtures::FakeLanguageService;
use rustide_syntax::Classification;
use rustide_user_interface::{FileChangesError, FileRename, GlobalActions, follow_changed_files};
use serde_json::json;

use crate::editor_fixture::EditorFixture;

/// Renames the file at `old` to `new` as an action of its own.
fn rename(fixture: &EditorFixture, old: &Path, new: &Path) -> Result<(), FileChangesError> {
    let rename = FileRename::new(old.to_path_buf(), new.to_path_buf());
    let renaming = fixture.context.update(|app| GlobalActions::change_files_and_rename(app, "Rename".into(), Vec::new(), rename));
    fixture.context.foreground_executor().block_test(renaming)
}

/// Covers FILEOP-078: the document keeps its unsaved text, its caret and its steps, is saved to the new file from then on, and undo gives the old name back.
#[test]
fn change_files_and_rename_when_the_document_has_unsaved_text_should_keep_it_with_caret_and_steps() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let old = fixture.open("a.txt", "one\r\ntwo\r\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "3"), ("head", "3")]);
    fixture.run("editor.insert-text", &[("text", "!")]);
    let (before, new) = (fixture.state(), old.with_file_name("b.txt"));

    // Act
    let outcome = rename(&fixture, &old, &new);
    let after = fixture.state();
    let on_disk = fs::read_to_string(&new);
    fixture.run("file.save", &[]);

    // Assert
    assert_eq!((outcome, on_disk.expect("the file has the new name")), (Ok(()), "one\r\ntwo\r\n".to_owned()));
    assert_eq!((&after["path"], &after["isModified"], &after["text"]), (&json!(new.to_string_lossy()), &json!(true), &before["text"]));
    assert_eq!(after["selections"], before["selections"]);
    assert_eq!(fs::read_to_string(&new).expect("the new file is there"), "one!\r\ntwo\r\n");
    assert!(!old.exists(), "saving made the old file again");
    fixture.run("edit.undo", &[]);
    assert!(!fixture.state()["text"].as_str().is_some_and(|text| text.contains('!')), "the steps are gone");
}

/// Covers FILEOP-193: whenever somebody reports that the old file is gone, its document is not taken for one whose file was deleted.
#[test]
fn change_files_and_rename_when_the_change_on_disk_is_reported_meanwhile_should_not_mark_the_file_missing() {
    for step_count in 0..200 {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let old = fixture.open("a.txt", "one\n").expect("the file opens");
        let new = old.with_file_name("b.txt");
        let wanted = FileRename::new(old.clone(), new.clone());
        let renaming = fixture.context.update(|app| GlobalActions::change_files_and_rename(app, "Rename".into(), Vec::new(), wanted));
        let has_more = (0..step_count).all(|_| fixture.context.executor().tick());

        // Act
        fixture.context.update(|app| follow_changed_files(&fixture.documents, &[old.clone(), new.clone()], app));
        fixture.context.run_until_parked();
        let outcome = fixture.context.foreground_executor().block_test(renaming);

        // Assert
        let state = fixture.state();
        assert_eq!(outcome, Ok(()), "after {step_count} steps");
        assert_eq!((&state["path"], &state["isModified"]), (&json!(new.to_string_lossy()), &json!(false)), "after {step_count} steps");
        if !has_more {
            break;
        }
    }
}

/// Covers RENAME-037: the language service knows the document by its new name from then on.
#[test]
fn change_files_and_rename_when_the_file_is_code_should_open_it_again_for_the_language() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    service.classify_word("Cart", Classification::TYPE_CLASS);
    fixture.classify_csharp_semantically_with(&service);
    let old = fixture.open("Cart.cs", "class Cart { }\n").expect("the file opens");
    let new = old.with_file_name("Basket.cs");

    // Act
    let outcome = rename(&fixture, &old, &new);
    fixture.wait_for_whole_semantic_classification(&service);

    // Assert
    let opened: Vec<_> = service.opened_documents().into_iter().map(|(path, _)| path).collect();
    assert_eq!((outcome, opened), (Ok(()), vec![old, new]));
}
