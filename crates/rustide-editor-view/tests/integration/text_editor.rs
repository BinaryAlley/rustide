//! Integration tests for the text editor, driven through its commands as automation drives it (AGENTS.md rule 62).

use std::fs;

use rustide_commands::CommandOutcome;
use serde_json::Value;

use crate::editor_fixture::EditorFixture;

/// A C# file of our own with nested blocks.
const SAMPLE: &str = "namespace Sample\n{\n    class Shelf\n    {\n        void Fill()\n        {\n            Count = 1;\n        }\n    }\n}\n";

/// Returns the regions of the state as (header line, collapsed).
fn regions(fixture: &EditorFixture) -> Vec<(u64, bool)> {
    let state = fixture.state();
    let all = state.get("regions").and_then(Value::as_array).cloned().unwrap_or_default();
    all.iter()
        .map(|region| {
            (region.get("headerLine").and_then(Value::as_u64).unwrap_or_default(), region.get("isCollapsed").and_then(Value::as_bool).unwrap_or_default())
        })
        .collect()
}

#[test]
fn open_file_when_the_file_is_csharp_should_show_its_text_position_and_regions() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");

    // Assert
    let state = fixture.state();
    assert_eq!(fixture.status(), "ready", "EDITOR-079");
    assert_eq!(fixture.text(), SAMPLE);
    assert_eq!(state.get("caret"), Some(&serde_json::json!({ "line": 1, "character": 1 })), "EDITOR-046");
    assert_eq!(state.get("lineEnding").and_then(Value::as_str), Some("LF"), "EDITOR-048");
    assert_eq!(state.get("indentation").and_then(Value::as_str), Some("SPC"), "EDITOR-047");
    assert_eq!(state.get("zoomPercent").and_then(Value::as_u64), Some(100), "EDITOR-043: a new document opens at 100%");
    assert_eq!(regions(&fixture), [(1, false), (3, false), (5, false)], "EDITOR-013");
}

#[test]
fn insert_text_and_new_line_when_typing_should_edit_mark_modified_and_undo_as_one_step() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    let after_one = SAMPLE.find("1;").map_or(0, |index| index + 1);
    fixture.run("editor.set-selection", &[("anchor", &after_one.to_string())]);

    // Act
    fixture.run("editor.insert-text", &[("text", "2")]);
    fixture.run("editor.insert-text", &[("text", "3")]);
    fixture.run("editor.new-line", &[]);
    let typed = fixture.text();
    let modified = fixture.state().get("isModified").cloned();
    fixture.run("edit.undo", &[]);
    fixture.run("edit.undo", &[]);

    // Assert
    assert!(typed.contains("Count = 123\n            ;\n"), "EDITOR-064, EDITOR-066: {typed:?}");
    assert_eq!(modified, Some(Value::Bool(true)), "DOCWELL-009");
    assert_eq!(fixture.text(), SAMPLE, "EDITOR-069: the typed run undoes as one step");
    assert_eq!(fixture.state().get("isModified"), Some(&Value::Bool(false)));
    assert_eq!(fixture.run("edit.redo", &[]), CommandOutcome::Completed);
}

#[test]
fn caret_commands_when_run_should_move_and_extend_the_selection() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");

    // Act
    fixture.run("editor.caret-down", &[]);
    fixture.run("editor.caret-down", &[]);
    fixture.run("editor.caret-line-start", &[]);
    let home = fixture.selection();
    fixture.run("editor.caret-word-right", &[]);
    let word = fixture.selection();
    fixture.run("editor.select-line-end", &[]);
    let extended = fixture.selection();
    fixture.run("editor.clear-selection", &[]);
    let cleared = fixture.selection();
    fixture.run("edit.select-all", &[]);
    let everything = fixture.selection();
    fixture.run("editor.caret-document-end", &[]);
    let end = fixture.selection();
    fixture.run("editor.caret-page-up", &[]);
    let paged = fixture.selection();

    // Assert
    assert_eq!(home, (23, 23), "EDITOR-050: Home goes to the first character that is not a space");
    assert_eq!(word, (29, 29), "EDITOR-051");
    assert_eq!(extended, (29, 34), "EDITOR-056");
    assert_eq!(cleared, (34, 34), "EDITOR-058");
    assert_eq!(everything, (0, SAMPLE.len() as u64), "EDITOR-057");
    assert_eq!(end, (SAMPLE.len() as u64, SAMPLE.len() as u64), "EDITOR-053");
    assert_eq!(paged, (0, 0), "EDITOR-052");
}

#[test]
fn every_caret_command_when_run_should_complete() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    let commands = [
        "editor.caret-right",
        "editor.caret-left",
        "editor.caret-up",
        "editor.caret-word-left",
        "editor.caret-page-down",
        "editor.caret-line-end",
        "editor.caret-document-start",
        "editor.caret-view-top",
        "editor.caret-view-bottom",
        "editor.select-left",
        "editor.select-right",
        "editor.select-up",
        "editor.select-down",
        "editor.select-word-left",
        "editor.select-word-right",
        "editor.select-page-up",
        "editor.select-page-down",
        "editor.select-line-start",
        "editor.select-document-start",
        "editor.select-document-end",
        "editor.select-view-top",
        "editor.select-view-bottom",
        "editor.scroll-line-down",
        "editor.scroll-line-up",
    ];

    for command in commands {
        // Act
        let outcome = fixture.run(command, &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
    }
}

#[test]
fn delete_and_indent_commands_when_run_should_edit_around_the_caret() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.cs", "one two\nthree\n").expect("the file opens");

    // Act
    fixture.run("editor.set-selection", &[("anchor", "4")]);
    fixture.run("editor.delete-word-forward", &[]);
    let word_deleted = fixture.text();
    fixture.run("editor.delete-backward", &[]);
    fixture.run("edit.delete", &[]);
    let characters_deleted = fixture.text();
    fixture.run("editor.indent", &[]);
    let indented = fixture.text();
    fixture.run("editor.outdent", &[]);
    fixture.run("editor.delete-word-backward", &[]);
    let outdented = fixture.text();

    // Assert
    assert_eq!(word_deleted, "one \nthree\n", "EDITOR-065");
    assert_eq!(characters_deleted, "onethree\n");
    assert_eq!(indented, "one three\n", "EDITOR-067: Tab inserts up to the next indent stop");
    assert_eq!(outdented, "three\n", "EDITOR-068");
}

#[test]
fn copy_cut_and_paste_when_nothing_is_selected_should_move_whole_lines() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("lines.cs", "first\nsecond\nthird\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "8")]);

    // Act
    fixture.run("edit.cut", &[]);
    let after_cut = fixture.text();
    fixture.run("editor.caret-document-start", &[]);
    fixture.run("edit.paste", &[]);
    let after_paste = fixture.text();
    fixture.run("edit.copy", &[]);
    fixture.run("edit.paste", &[]);
    let after_copy = fixture.text();

    // Assert
    assert_eq!(after_cut, "first\nthird\n", "EDITOR-071");
    assert_eq!(after_paste, "second\nfirst\nthird\n", "a whole line pastes above the caret's line");
    assert_eq!(after_copy, "second\nfirst\nfirst\nthird\n");
}

#[test]
fn line_cut_and_line_delete_when_run_should_remove_the_caret_line() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("lines.cs", "first\nsecond\nthird\n").expect("the file opens");

    // Act
    fixture.run("edit.line-cut", &[]);
    let cut = fixture.text();
    fixture.run("edit.line-delete", &[]);
    let deleted = fixture.text();
    fixture.run("edit.paste", &[]);

    // Assert
    assert_eq!(cut, "second\nthird\n", "EDITOR-072");
    assert_eq!(deleted, "third\n");
    assert_eq!(fixture.text(), "first\nthird\n", "a cut line pastes as a whole line");
}

#[test]
fn outlining_commands_when_run_should_collapse_and_expand_regions() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shelf.cs", SAMPLE).expect("the file opens");

    // Act
    let glyph = fixture.run("editor.toggle-outlining-at-line", &[("line", "5")]);
    let after_glyph = regions(&fixture);
    fixture.run("edit.toggle-all-outlining", &[]);
    let after_mixed = regions(&fixture);
    fixture.run("edit.toggle-all-outlining", &[]);
    let after_expanded = regions(&fixture);
    fixture.run("editor.set-selection", &[("anchor", "70")]);
    fixture.run("edit.toggle-all-outlining", &[]);
    fixture.run("edit.toggle-outlining-expansion", &[]);
    let at_caret = regions(&fixture);
    let caret_after_collapse = fixture.selection();
    fixture.run("edit.stop-outlining", &[]);
    let stopped = fixture.state().get("isOutliningOn").cloned();
    fixture.run("edit.start-automatic-outlining", &[]);

    // Assert
    assert_eq!(glyph, CommandOutcome::Completed);
    assert_eq!(after_glyph, [(1, false), (3, false), (5, true)], "EDITOR-014");
    assert_eq!(after_mixed, [(1, false), (3, false), (5, false)], "EDITOR-074: some collapsed expands all");
    assert_eq!(after_expanded, [(1, true), (3, true), (5, true)], "EDITOR-074: none collapsed collapses all");
    assert_eq!(at_caret, [(1, false), (3, false), (5, true)], "EDITOR-073: the innermost region at the caret collapses");
    assert_eq!(caret_after_collapse, (60, 60), "the caret moves out of the hidden text, to the header line's end");
    assert_eq!(stopped, Some(Value::Bool(false)), "EDITOR-076");
    assert_eq!(fixture.state().get("isOutliningOn"), Some(&Value::Bool(true)));
}

#[test]
fn outlining_commands_when_nothing_can_be_toggled_should_fail_and_say_why() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("plain.txt", "no regions here\n").expect("the file opens");

    // Act
    let at_line = fixture.run("editor.toggle-outlining-at-line", &[("line", "1")]);
    let bad_line = fixture.run("editor.toggle-outlining-at-line", &[("line", "zero")]);
    let at_caret = fixture.run("edit.toggle-outlining-expansion", &[]);
    let definitions = fixture.run("edit.collapse-to-definitions", &[]);

    // Assert
    assert!(matches!(at_line, CommandOutcome::Failed { .. }), "{at_line:?}");
    assert!(matches!(bad_line, CommandOutcome::Failed { .. }), "{bad_line:?}");
    assert!(matches!(at_caret, CommandOutcome::Failed { .. }), "{at_caret:?}");
    assert!(matches!(definitions, CommandOutcome::NotImplemented { .. }), "EDITOR-075 needs a language service: {definitions:?}");
}

#[test]
fn zoom_commands_when_run_should_step_and_set_the_active_editors_zoom_only() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let first = fixture.open("a.cs", "a\n").expect("the file opens");
    fixture.open("b.cs", "b\n").expect("the file opens");

    // Act
    fixture.run("view.zoom-in", &[]);
    let zoomed_in = fixture.state().get("zoomPercent").cloned();
    fixture.run("view.zoom-out", &[]);
    fixture.run("view.zoom-out", &[]);
    let zoomed_out = fixture.state().get("zoomPercent").cloned();
    fixture.run("editor.zoom-400", &[]);
    let preset = fixture.state().get("zoomPercent").cloned();
    fixture.run("window.activate-document", &[("path", &first.to_string_lossy())]);

    // Assert
    assert_eq!(zoomed_in, Some(Value::from(150)), "EDITOR-078");
    assert_eq!(zoomed_out, Some(Value::from(70)));
    assert_eq!(preset, Some(Value::from(400)), "EDITOR-042");
    assert_eq!(fixture.state().get("zoomPercent"), Some(&Value::from(100)), "EDITOR-043: zoom belongs to each view");
}

#[test]
fn save_when_edited_should_write_the_file_in_its_encoding_and_clear_the_marker() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.file("crlf.cs", [0xEF, 0xBB, 0xBF, b'a', b'\r', b'\n']).expect("the file can be written");
    fixture.run("file.open-file", &[("path", &path.to_string_lossy())]);
    fixture.run("editor.caret-document-end", &[]);
    fixture.run("editor.insert-text", &[("text", "b\nc")]);

    // Act
    let outcome = fixture.run("file.save", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed, "EDITOR-080");
    assert_eq!(fs::read(&path).ok(), Some(b"\xEF\xBB\xBFa\r\nb\r\nc".to_vec()), "the encoding and line endings stay");
    assert_eq!(fixture.state().get("isModified"), Some(&Value::Bool(false)));
    assert_eq!(fixture.state().get("encoding").and_then(Value::as_str), Some("UTF-8 with BOM"));
}

#[test]
fn edits_when_the_structure_changes_should_find_the_regions_again() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("grow.cs", "a\n").expect("the file opens");

    // Act
    fixture.run("editor.caret-document-end", &[]);
    fixture.run("editor.insert-text", &[("text", "b {\n}\n")]);
    fixture.wait_for_structure();

    // Assert
    assert_eq!(regions(&fixture), [(2, false)], "EDITOR-013: regions follow the text");
}

#[test]
fn editor_commands_when_the_document_is_missing_or_not_open_should_fail() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let nothing_open = fixture.run("editor.caret-left", &[]);
    let wrong_path = fixture.run("editor.caret-left", &[("path", "C:/not/open.cs")]);
    let missing_argument = {
        fixture.open("a.cs", "a\n").expect("the file opens");
        fixture.run("editor.insert-text", &[])
    };
    let bad_offset = fixture.run("editor.set-selection", &[("anchor", "first")]);
    let nothing_to_undo = fixture.run("edit.undo", &[]);
    let nothing_to_redo = fixture.run("edit.redo", &[]);

    // Assert
    for outcome in [nothing_open, wrong_path, missing_argument, bad_offset, nothing_to_undo, nothing_to_redo] {
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    }
}
