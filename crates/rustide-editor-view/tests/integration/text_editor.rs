//! Integration tests for the text editor, driven through its commands as automation drives it (AGENTS.md rule 62).

use std::{fs, ops::Range, sync::Arc};

use gpui::{ClipboardItem, Focusable as _, hsla, px};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_language::{LanguageServiceError, fixtures::FakeLanguageService};
use rustide_syntax::{Classification, ClassificationUpdate, ClassifiedSpan, fixtures::FakeClassifier};
use rustide_text::{ByteOffset, LineIndex, TextChange, TextPosition};
use rustide_user_interface::{CommandDispatcher, TextField, TextFieldStyle, open_at_place};
use rustide_workspace::SourcePosition;
use serde_json::{Value, json};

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

/// Covers EDITOR-039, COMPLETION-080 and ADR 0004.
#[test]
fn register_text_editor_when_called_should_register_its_settings() {
    // Act
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Assert
    let registered = fixture.setting_names();
    for name in [
        "editor.horizontal-scroll-bar-location",
        "editor.line-spacing",
        "completion-list.default-mode",
        "completion-list.last-mode",
        "editor.auto-detect-utf8-encoding",
    ] {
        assert!(registered.contains(&name), "{name} is registered with a description: {registered:?}");
    }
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

/// Covers EDITOR-065: the cases that were observed (question 38).
#[test]
fn delete_word_forward_when_run_should_delete_up_to_the_next_word_or_sign() {
    // Arrange
    let cases = [
        ("one two three", "4", "one three"),
        ("one two three", "5", "one tthree"),
        ("one two    three four", "7", "one twothree four"),
        ("one two three", "3", "onetwo three"),
        ("one two    three four", "4", "one three four"),
        ("one two, three", "4", "one , three"),
        ("one two\nthree", "4", "one \nthree"),
        ("one\n   two three", "3", "onetwo three"),
    ];

    for (text, caret, expected) in cases {
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("notes.txt", text).expect("the file opens");
        fixture.run("editor.set-selection", &[("anchor", caret)]);

        // Act
        fixture.run("editor.delete-word-forward", &[]);

        // Assert
        assert_eq!(fixture.text(), expected, "text: {text:?}, caret: {caret}");
    }
}

/// Covers EDITOR-065: the cases that were observed (question 40), and that one Undo takes each back.
#[test]
fn delete_word_backward_when_run_should_delete_back_to_the_start_of_the_word_or_signs() {
    // Arrange
    let cases = [
        ("one two three", "4", "two three"),
        ("one two three", "5", "one wo three"),
        ("one two three", "3", " two three"),
        ("one two three", "13", "one two "),
        ("one two   ", "10", "one "),
        ("one    two three", "7", "two three"),
        ("one(two) three", "4", "onetwo) three"),
        ("one(two) three", "8", "one(two three"),
        ("one, two", "5", "onetwo"),
        ("zero\n   one two", "8", "zero\none two"),
        ("one two three\none two three", "14", "one two one two three"),
        ("zero\n\none two", "6", "zero\none two"),
    ];

    for (text, caret, expected) in cases {
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("notes.txt", text).expect("the file opens");
        fixture.run("editor.set-selection", &[("anchor", caret)]);

        // Act
        fixture.run("editor.delete-word-backward", &[]);
        let deleted = fixture.text();
        fixture.run("edit.undo", &[]);

        // Assert
        assert_eq!(deleted, expected, "text: {text:?}, caret: {caret}");
        assert_eq!(fixture.text(), text, "caret: {caret}");
    }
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

/// Covers MENUBAR-030 and the disabled field among the edge cases of specs/shell/text-field.md: the commands that change or select the text are for enabled
/// fields only, and never go to the document instead.
#[test]
fn edit_commands_when_the_focused_text_field_is_disabled_should_be_disabled() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("lines.cs", "first\n").expect("the file opens");
    let black = hsla(0.0, 0.0, 0.0, 1.0);
    let style = TextFieldStyle { caret: black, caret_width: px(1.0), selection: black };
    let mut context = fixture.context.clone();
    let (field, window) = context.add_window_view(|_, field_context| TextField::new("text", style, field_context));
    window.update(|shown, app| {
        app.write_to_clipboard(ClipboardItem::new_string("pasted".to_owned()));
        shown.focus(&field.focus_handle(app), app);
    });
    field.update(window, TextField::select_all);
    window.run_until_parked();

    let enabled = [true, false].map(|is_enabled| {
        // Act
        field.update(window, |changed, field_context| changed.set_enabled(is_enabled, field_context));
        window.run_until_parked();
        ["edit.cut", "edit.copy", "edit.paste", "edit.delete", "edit.select-all"]
            .map(|id| fixture.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id))))
    });

    // Assert
    assert_eq!(enabled, [[true; 5], [false; 5]], "while the field is enabled, and while it is not");
    assert_eq!(fixture.text(), "first\n");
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
    fixture.run("edit.toggle-all-outlining", &[]);
    fixture.run("editor.set-selection", &[("anchor", "70")]);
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
    assert_eq!(caret_after_collapse, (41, 41), "EDITOR-095: the caret moves out of the hidden text, to the start of the header line");
    assert_eq!(stopped, Some(Value::Bool(false)), "EDITOR-076");
    assert_eq!(fixture.state().get("isOutliningOn"), Some(&Value::Bool(true)));
}

/// Covers FINDFILES-011, FINDFILES-023 and FINDFILES-034: what searches documents reads the text as it is in the editor, and selects what it found there, also
/// when the file is only being opened for it and when a collapsed region hides it.
#[test]
fn open_at_place_when_the_place_is_a_range_should_select_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.file("Shelf.cs", SAMPLE).expect("the file can be written");
    let place = |line, column| SourcePosition { line, column: Some(column) };
    let go_to = |range: Range<SourcePosition>| {
        let outcome = fixture.context.update(|app| open_at_place(&fixture.documents, &path, Some(range), app));
        fixture.context.run_until_parked();
        outcome
    };
    let count = SAMPLE.find("Count").expect("the sample has the text");
    let offset = |index: usize| u64::try_from(index).expect("the offset is small");

    // Act
    let while_opening = (go_to(place(7, 13)..place(7, 18)), fixture.selection());
    fixture.run("editor.insert-text", &[("text", "Total")]);
    fixture.run("edit.toggle-all-outlining", &[]);
    let when_hidden = (go_to(place(7, 13)..place(7, 18)), fixture.selection());

    // Assert
    let selected = (offset(count), offset(count + 5));
    assert_eq!(while_opening, (Ok(()), selected));
    assert_eq!(when_hidden, (Ok(()), selected));
    assert_eq!(regions(&fixture), [(1, false), (3, false), (5, false)]);
    let entry = fixture.context.read(|app| fixture.documents.read(app).active().cloned()).expect("the document is open");
    let (text, range) = fixture.context.read(|app| (entry.text_snapshot(app), entry.selected_range(app)));
    assert_eq!(text.map(|snapshot| snapshot.to_text()), Some(SAMPLE.replace("Count", "Total")));
    let at = |column| TextPosition::new(LineIndex::new(6), ByteOffset::new(column));
    assert_eq!(range, Some(at(12)..at(17)));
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

#[test]
fn toggle_outlining_at_line_when_the_caret_is_out_of_view_should_keep_the_view_where_it_is() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let text = format!("{}block\n{{\n    inner;\n}}\n", "line\n".repeat(200));
    fixture.open("long.cs", &text).expect("the file opens");
    for _ in 0..190 {
        fixture.run("editor.scroll-line-down", &[]);
    }
    let before = fixture.state().get("firstVisibleLine").cloned();

    // Act
    let outcome = fixture.run("editor.toggle-outlining-at-line", &[("line", "201")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(fixture.state().get("firstVisibleLine").cloned(), before, "EDITOR-014: collapsing does not scroll to the caret");
    assert_eq!(fixture.selection(), (0, 0), "the caret outside the region stays where it was");
}

#[test]
fn toggle_outlining_expansion_when_the_region_starts_above_the_view_should_show_its_first_line_at_the_top() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let text = format!("block\n{{\n{}}}\n", "    inner;\n".repeat(100));
    fixture.open("long.cs", &text).expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "200")]);
    for _ in 0..40 {
        fixture.run("editor.scroll-line-down", &[]);
    }

    // Act
    let outcome = fixture.run("edit.toggle-outlining-expansion", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(fixture.state().get("firstVisibleLine"), Some(&Value::from(1)), "EDITOR-095: the region's first line shows at the top");
    assert_eq!(fixture.selection(), (0, 0), "EDITOR-095: the caret goes to the start of the collapsed line");
}

#[test]
fn toggle_all_outlining_when_the_view_is_scrolled_should_keep_its_top_line() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let text = format!("{}last\n{{\n    inner;\n}}\n", "line\n".repeat(100));
    fixture.open("long.cs", &text).expect("the file opens");
    for _ in 0..50 {
        fixture.run("editor.scroll-line-down", &[]);
    }
    let before = fixture.state().get("firstVisibleLine").cloned();

    // Act
    fixture.run("edit.toggle-all-outlining", &[]);

    // Assert
    assert_eq!(fixture.state().get("firstVisibleLine").cloned(), before, "EDITOR-094");
}

/// Returns the selections of the state as (anchor, head).
pub(crate) fn selections(fixture: &EditorFixture) -> Vec<(u64, u64)> {
    let state = fixture.state();
    let all = state.get("selections").and_then(Value::as_array).cloned().unwrap_or_default();
    all.iter()
        .map(|each| (each.get("anchor").and_then(Value::as_u64).unwrap_or_default(), each.get("head").and_then(Value::as_u64).unwrap_or_default()))
        .collect()
}

#[test]
fn multiple_caret_commands_when_run_should_add_carets_and_type_at_each() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Words.txt", "cat dog cat\nbird cat\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "1")]);

    // Act
    let word = fixture.run("edit.insert-next-matching-caret", &[]);
    fixture.run("edit.insert-next-matching-caret", &[]);
    let two = selections(&fixture);
    fixture.run("edit.skip-next-matching-caret", &[]);
    let skipped = selections(&fixture);
    fixture.run("edit.insert-carets-at-all-matching", &[]);
    let all = selections(&fixture);
    let primary = fixture.state().get("primarySelection").and_then(Value::as_u64);
    fixture.run("editor.insert-text", &[("text", "ox")]);
    let typed = fixture.text();
    fixture.run("edit.insert-caret", &[("anchor", "0")]);
    let added = selections(&fixture).len();
    fixture.run("editor.clear-selection", &[]);

    // Assert
    assert_eq!(word, CommandOutcome::Completed);
    assert_eq!(two, [(0, 3), (8, 11)], "EDITOR-097");
    assert_eq!(skipped, [(0, 3), (17, 20)], "EDITOR-098");
    assert_eq!(all, [(0, 3), (8, 11), (17, 20)], "EDITOR-099");
    assert_eq!(primary, Some(2), "EDITOR-085: the state names the primary selection");
    assert_eq!(typed, "ox dog ox\nbird ox\n", "EDITOR-100");
    assert_eq!(added, 4, "EDITOR-096");
    assert_eq!(selections(&fixture).len(), 1, "EDITOR-102");
}

#[test]
fn column_commands_when_run_should_extend_a_rectangle_of_carets() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Grid.txt", "abcd\nefgh\nijkl\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "1")]);

    // Act
    fixture.run("editor.column-extend-down", &[]);
    fixture.run("editor.column-extend-right", &[]);
    let extended = selections(&fixture);
    let rectangle = fixture.run("editor.select-column-rectangle", &[("anchorLine", "1"), ("anchorColumn", "2"), ("headLine", "3"), ("headColumn", "4")]);
    let dragged = selections(&fixture);
    let wrong = fixture.run("editor.select-column-rectangle", &[("anchorLine", "0"), ("anchorColumn", "1"), ("headLine", "1"), ("headColumn", "1")]);

    // Assert
    assert_eq!(extended, [(1, 2), (6, 7)], "EDITOR-103");
    assert_eq!(rectangle, CommandOutcome::Completed);
    assert_eq!(dragged, [(1, 3), (6, 8), (11, 13)], "EDITOR-104");
    assert!(matches!(wrong, CommandOutcome::Failed { .. }), "lines count from 1");
}

#[test]
fn line_commands_when_run_should_move_duplicate_and_comment_lines() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Lines.cs", "a();\nb();").expect("the file opens");

    // Act
    fixture.run("edit.move-selected-lines-down", &[]);
    let moved = fixture.text();
    let at_bottom = fixture.run("edit.move-selected-lines-down", &[]);
    fixture.run("edit.duplicate", &[]);
    let duplicated = fixture.text();
    fixture.run("edit.toggle-line-comment", &[]);
    let commented = fixture.text();
    fixture.run("edit.uncomment-selection", &[]);
    fixture.run("edit.make-uppercase", &[]);
    let nothing_selected = fixture.text();

    // Assert
    assert_eq!(moved, "b();\na();", "EDITOR-105");
    assert!(matches!(at_bottom, CommandOutcome::Failed { .. }), "AGENTS.md rule 30: nothing moved, so the command says so");
    assert_eq!(duplicated, "b();\na();\na();", "EDITOR-106");
    assert_eq!(commented, "b();\na();\n//a();", "EDITOR-110");
    assert_eq!(nothing_selected, "b();\na();\na();", "EDITOR-109: nothing selected, nothing changed");
}

#[test]
fn selection_and_text_commands_when_run_should_change_what_they_name() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Code.cs", "f(one two);\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "1")]);

    // Act
    let brace = fixture.run("edit.go-to-brace", &[]);
    let at_match = fixture.selection();
    fixture.run("edit.go-to-brace-extend", &[]);
    let extended = fixture.selection();
    fixture.run("edit.swap-anchor", &[]);
    let swapped = fixture.selection();
    fixture.run("editor.set-selection", &[("anchor", "3")]);
    fixture.run("edit.expand-selection", &[]);
    let expanded = fixture.selection();
    let contracted = fixture.run("edit.contract-selection", &[]);
    let not_expanded = fixture.run("edit.contract-selection", &[]);
    fixture.run("edit.word-transpose", &[]);
    let transposed = fixture.text();

    // Assert
    assert_eq!(brace, CommandOutcome::Completed, "EDITOR-113");
    assert_eq!(at_match, (10, 10));
    assert_eq!(extended, (10, 1));
    assert_eq!(swapped, (1, 10), "EDITOR-112");
    assert_eq!(expanded, (2, 5), "EDITOR-108");
    assert_eq!(contracted, CommandOutcome::Completed);
    assert!(matches!(not_expanded, CommandOutcome::Failed { .. }), "AGENTS.md rule 30");
    assert_eq!(transposed, "f(two one);\n", "EDITOR-111");
}

#[test]
fn comment_commands_when_the_language_has_no_line_comments_should_fail() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Notes.txt", "plain\n").expect("the file opens");

    // Act
    let outcome = fixture.run("edit.comment-selection", &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "EDITOR-110, AGENTS.md rule 30");
    assert_eq!(fixture.text(), "plain\n");
}

#[test]
fn whitespace_and_line_opening_commands_when_run_should_edit_around_the_caret() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Spaces.cs", "a   b\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "2")]);

    // Act
    fixture.run("edit.delete-horizontal-white-space", &[]);
    let joined = fixture.text();
    fixture.run("edit.line-open-below", &[]);
    fixture.run("edit.line-open-above", &[]);
    fixture.run("edit.line-transpose", &[]);

    // Assert
    assert_eq!(joined, "ab\n", "EDITOR-114");
    assert_eq!(fixture.text(), "ab\n\n\n", "EDITOR-107, EDITOR-111");
}

#[test]
fn set_zoom_when_run_should_take_a_typed_percent_and_refuse_anything_else() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Zoom.cs", SAMPLE).expect("the file opens");

    // Act
    let typed = fixture.run("editor.set-zoom", &[("percent", "135%")]);
    let zoom = fixture.state().get("zoomPercent").and_then(Value::as_u64);
    let outside = fixture.run("editor.set-zoom", &[("percent", "401")]);
    let not_a_number = fixture.run("editor.set-zoom", &[("percent", "big")]);

    // Assert
    assert_eq!(typed, CommandOutcome::Completed);
    assert_eq!(zoom, Some(135), "EDITOR-042: any whole percent from 20 to 400");
    assert!(matches!(outside, CommandOutcome::Failed { .. }), "EDITOR-042");
    assert!(matches!(not_a_number, CommandOutcome::Failed { .. }));
    assert_eq!(fixture.state().get("zoomPercent").and_then(Value::as_u64), Some(135), "a refused zoom changes nothing");
}

#[test]
fn column_commands_when_a_line_is_shorter_should_report_how_far_past_its_end_the_caret_stands() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Short.txt", "abcdef\nab\nabcdef\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "4")]);

    // Act
    fixture.run("editor.column-extend-down", &[]);
    let state = fixture.state();
    let past_end: Vec<u64> = state
        .get("selections")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |all| all.iter().filter_map(|each| each.get("headColumnsPastLineEnd").and_then(Value::as_u64)).collect());
    fixture.run("editor.insert-text", &[("text", "X")]);

    // Assert
    assert_eq!(past_end, [0, 2], "EDITOR-116: automation reports the columns past the line's end");
    assert_eq!(state.get("caret"), Some(&serde_json::json!({ "line": 2, "character": 5 })), "EDITOR-116: Ch counts them");
    assert_eq!(fixture.text(), "abcdXef\nab  X\nabcdef\n");
}

/// A C# file of our own with a character of two bytes before a classified word.
const CLASSIFIED_SAMPLE: &str = "class Shelf\n{\n    int caf\u{e9} = total;\n}\n";

/// Returns a fake classifier that classifies the words of [`CLASSIFIED_SAMPLE`].
fn sample_classifier() -> Arc<FakeClassifier> {
    let classifier = Arc::new(FakeClassifier::default());
    classifier.classify_word("class", Classification::new("keyword"));
    classifier.classify_word("Shelf", Classification::new("type.class"));
    classifier.classify_word("caf\u{e9}", Classification::new("variable"));
    classifier.classify_word("total", Classification::new("variable"));
    classifier
}

#[test]
fn open_file_when_a_classifier_serves_the_file_should_report_the_classified_lines() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let classifier = sample_classifier();
    fixture.classify_csharp_with(&classifier);

    // Act
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    fixture.wait_for_classifications();

    // Assert
    let expected = json!([
        { "line": 1, "spans": [
            { "character": 1, "length": 5, "classification": "keyword" },
            { "character": 7, "length": 5, "classification": "type.class" },
        ] },
        { "line": 3, "spans": [
            { "character": 9, "length": 4, "classification": "variable" },
            { "character": 16, "length": 5, "classification": "variable" },
        ] },
    ]);
    assert_eq!(fixture.state().get("classifiedLines"), Some(&expected), "character columns and lengths count characters, not bytes");
    assert_eq!(classifier.started_document_count(), 1, "the editor starts one document classifier for the opened file");
    let calls = classifier.calls();
    assert_eq!(calls.first().map(|(snapshot, change)| (snapshot.to_text(), *change)), Some((CLASSIFIED_SAMPLE.to_owned(), None)));
}

#[test]
fn insert_text_when_a_classifier_serves_the_file_should_classify_the_edited_text_and_report_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let classifier = sample_classifier();
    fixture.classify_csharp_with(&classifier);
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    fixture.wait_for_classifications();
    let offset = CLASSIFIED_SAMPLE.find("total").expect("the sample has the word");
    fixture.run("editor.set-selection", &[("anchor", &offset.to_string())]);

    // Act
    fixture.run("editor.insert-text", &[("text", "x")]);
    fixture.wait_for_classifications();

    // Assert
    let calls = classifier.calls();
    let (snapshot, change) = calls.last().cloned().expect("the editor classified the text");
    assert_eq!(snapshot.to_text(), fixture.text(), "the classifier was given the edited text");
    assert_eq!(change, Some(TextChange { start: ByteOffset::new(offset), old_end: ByteOffset::new(offset), new_end: ByteOffset::new(offset + 1) }));
    let line = fixture.state().get("classifiedLines").and_then(|lines| lines.get(1)).cloned();
    let expected = json!({ "line": 3, "spans": [
        { "character": 9, "length": 4, "classification": "variable" },
        { "character": 17, "length": 5, "classification": "variable" },
    ] });
    assert_eq!(line, Some(expected), "the classifications follow the typed text");
}

#[test]
fn open_file_when_no_classifier_serves_the_file_should_report_no_classified_lines() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let classifier = sample_classifier();
    fixture.classify_csharp_with(&classifier);

    // Act
    fixture.open("notes.txt", "class Shelf\n").expect("the file opens");
    fixture.wait_for_classifications();

    // Assert
    assert_eq!(fixture.state().get("classifiedLines"), Some(&json!([])));
    assert_eq!(classifier.started_document_count(), 0, "the classifier serves C# files only");
}

#[test]
fn open_file_when_classified_lines_are_out_of_view_should_report_the_visible_lines_only() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let classifier = sample_classifier();
    fixture.classify_csharp_with(&classifier);
    let text = format!("class First\n{}class Last\n", "x;\n".repeat(300));

    // Act
    fixture.open("Long.cs", &text).expect("the file opens");
    fixture.wait_for_classifications();

    // Assert
    let state = fixture.state();
    let first_visible = state.get("firstVisibleLine").and_then(Value::as_u64).expect("the state has the first visible line");
    let visible_rows = state.get("visibleRowCount").and_then(Value::as_u64).expect("the state has the visible row count");
    let lines: Vec<u64> = state
        .get("classifiedLines")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |all| all.iter().filter_map(|line| line.get("line").and_then(Value::as_u64)).collect());
    assert_eq!(lines.first(), Some(&1), "the first line is in view and classified");
    assert!(lines.iter().all(|line| *line >= first_visible && *line < first_visible + visible_rows), "only visible lines are reported: {lines:?}");
    assert!(!lines.contains(&302), "the last line is out of view");
}

/// Returns a fake language service that gives two names of [`CLASSIFIED_SAMPLE`] classifications of their own.
fn sample_language_service() -> Arc<FakeLanguageService> {
    let classifier = Arc::new(FakeLanguageService::default());
    classifier.classify_word("Shelf", Classification::new("type.record"));
    classifier.classify_word("total", Classification::new("field"));
    classifier
}

/// Returns the spans the state reports for the 1-based `line`, or `None` when it reports none.
fn classified_line(fixture: &EditorFixture, line: u64) -> Option<Value> {
    let state = fixture.state();
    let lines = state.get("classifiedLines").and_then(Value::as_array).cloned().unwrap_or_default();
    lines.iter().find(|found| found.get("line").and_then(Value::as_u64) == Some(line)).and_then(|found| found.get("spans")).cloned()
}

/// Returns the version of the active document's text, or `u64::MAX` when the state has none.
fn version_of(fixture: &EditorFixture) -> u64 {
    fixture.state().get("version").and_then(Value::as_u64).unwrap_or(u64::MAX)
}

/// Returns the version of the text each classify call was made for, oldest first.
fn classify_call_versions(classifier: &FakeLanguageService) -> Vec<u64> {
    classifier.classify_calls().iter().map(|(_, snapshot, _)| snapshot.version().get()).collect()
}

#[test]
fn open_file_when_a_language_service_serves_the_file_should_open_a_document_with_its_path_and_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = sample_language_service();
    fixture.classify_csharp_semantically_with(&semantic);

    // Act
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");

    // Assert
    let path = fixture.state().get("path").and_then(Value::as_str).unwrap_or_default().to_owned();
    let opened: Vec<(String, String, u64)> = semantic
        .opened_documents()
        .into_iter()
        .map(|(opened_path, snapshot)| (opened_path.display().to_string(), snapshot.to_text(), snapshot.version().get()))
        .collect();
    assert_eq!(opened, [(path, CLASSIFIED_SAMPLE.to_owned(), version_of(&fixture))]);
}

#[test]
fn insert_text_when_a_language_service_serves_the_file_should_give_its_document_every_new_version_in_order() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = sample_language_service();
    fixture.classify_csharp_semantically_with(&semantic);
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    let offset = CLASSIFIED_SAMPLE.find("total").expect("the sample has the word");
    fixture.run("editor.set-selection", &[("anchor", &offset.to_string())]);
    fixture.run("editor.insert-text", &[("text", "x")]);
    let first_version = version_of(&fixture);

    // Act
    fixture.run("editor.insert-text", &[("text", "y")]);

    // Assert
    let updates = semantic.updates(0);
    let versions: Vec<(u64, Option<TextChange>)> =
        updates.iter().map(|(snapshot, changes)| (snapshot.version().get(), changes.as_ref().map(|known| known.whole))).collect();
    let first_change = TextChange { start: ByteOffset::new(offset), old_end: ByteOffset::new(offset), new_end: ByteOffset::new(offset + 1) };
    let second_change = TextChange { start: ByteOffset::new(offset + 1), old_end: ByteOffset::new(offset + 1), new_end: ByteOffset::new(offset + 2) };
    assert_eq!(versions, [(first_version, Some(first_change)), (version_of(&fixture), Some(second_change))]);
    assert_eq!(updates.last().map(|(snapshot, _)| snapshot.to_text()), Some(fixture.text()), "the document was given the current text");
}

/// Covers FINDREF-029: the language service learns of each place, so that it can tell what lies between them from what was replaced.
#[test]
fn insert_text_when_there_are_two_carets_should_give_the_language_document_both_places() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = sample_language_service();
    fixture.classify_csharp_semantically_with(&semantic);
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    let end = CLASSIFIED_SAMPLE.len();
    fixture.run("editor.set-selection", &[("anchor", "0")]);
    fixture.run("edit.insert-caret", &[("anchor", &end.to_string())]);

    // Act
    fixture.run("editor.insert-text", &[("text", "x")]);

    // Assert
    let changes = semantic.updates(0).pop().and_then(|(_, changes)| changes).expect("the document is told what changed");
    let replaced: Vec<_> = changes.places.iter().map(|place| place.old.clone()).collect();
    assert_eq!(replaced, [0, end].map(|offset| ByteOffset::new(offset)..ByteOffset::new(offset)));
    assert_eq!((changes.whole.start, changes.whole.old_end), (ByteOffset::new(0), ByteOffset::new(end)));
}
#[test]
fn close_document_when_a_language_service_serves_the_file_should_drop_its_document() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = sample_language_service();
    fixture.classify_csharp_semantically_with(&semantic);
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    fixture.wait_for_semantic_classifications();

    // Act
    let outcome = fixture.run("window.close-document", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(semantic.opened_documents().len(), 1, "the file had one document");
    assert!(semantic.is_closed(0), "closing the file drops its document");
}

#[test]
fn open_file_when_the_text_has_been_still_for_a_short_while_should_classify_the_lines_in_view() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = sample_language_service();
    fixture.classify_csharp_semantically_with(&semantic);

    // Act
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    fixture.wait_for_semantic_classifications();

    // Assert
    let calls = semantic.classify_calls();
    let (document, snapshot, range) = calls.last().cloned().expect("the editor asked for the semantic classification");
    assert_eq!((document, snapshot.version().get()), (0, version_of(&fixture)), "the request is for the current text of the opened document");
    let last_line_end = ByteOffset::new(CLASSIFIED_SAMPLE.trim_end().len());
    assert!(range.start == ByteOffset::new(0) && range.end >= last_line_end, "every line of the sample is in view: {range:?}");
}

/// Covers SYNTAX-093: nobody types or scrolls in a file that was just opened, so there is nothing to wait for, with and without a window.
#[test]
fn open_file_when_no_time_has_passed_should_ask_for_the_colors_of_the_lines_in_view() {
    for has_window in [false, true] {
        // Arrange
        let mut fixture = EditorFixture::new().expect("the shell can be set up");
        let _window = has_window.then(|| fixture.open_window());
        let semantic = sample_language_service();
        semantic.hold_answers();
        fixture.classify_csharp_semantically_with(&semantic);

        // Act
        fixture.open("Long.cs", &format!("class First\n{}class Last\n", "x;\n".repeat(300))).expect("the file opens");

        // Assert
        assert_eq!(semantic.pending_call_count(), 1, "has a window: {has_window}: the opened file was not asked for at once");
        let asked_at_once = semantic.classify_calls().len();
        fixture.wait_for_semantic_classifications();
        assert_eq!(semantic.classify_calls().len(), asked_at_once, "has a window: {has_window}: the lines in view were asked for only after a pause");
    }
}

/// Covers SYNTAX-093 and SYNTAX-008: once the opened text was edited, the text has to stay still again before it is asked for.
#[test]
fn insert_text_when_the_file_was_just_opened_should_wait_until_the_text_stays_still() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = sample_language_service();
    semantic.hold_answers();
    fixture.classify_csharp_semantically_with(&semantic);
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    let opened_version = version_of(&fixture);

    // Act
    fixture.run("editor.insert-text", &[("text", "x")]);

    // Assert
    assert_eq!(classify_call_versions(&semantic), [opened_version], "the edited text was asked for at once");
    assert!(semantic.is_cancelled(0), "the request for the old text was dropped");
    fixture.wait_for_semantic_classifications();
    assert_eq!(classify_call_versions(&semantic), [opened_version, version_of(&fixture)]);
}

#[test]
fn open_file_when_the_file_is_longer_than_the_view_should_classify_only_the_lines_in_view() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = sample_language_service();
    semantic.hold_answers();
    fixture.classify_csharp_semantically_with(&semantic);
    let text = format!("class First\n{}class Last\n", "x;\n".repeat(300));
    let last_line_start = ByteOffset::new(text.len() - "class Last\n".len());

    // Act
    fixture.open("Long.cs", &text).expect("the file opens");
    fixture.wait_for_semantic_classifications();

    // Assert
    let (_, _, range) = semantic.classify_calls().first().cloned().expect("the editor asked for the semantic classification");
    assert!(range.start == ByteOffset::new(0) && range.end >= ByteOffset::new("class First".len()), "the first line is in view: {range:?}");
    assert!(range.end <= last_line_start, "the last line is out of view: {range:?}");
}

#[test]
fn insert_text_when_the_text_has_not_been_still_yet_should_not_ask_for_its_semantic_classification() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = sample_language_service();
    fixture.classify_csharp_semantically_with(&semantic);
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    fixture.wait_for_semantic_classifications();
    let still_version = version_of(&fixture);

    // Act
    fixture.run("editor.insert-text", &[("text", "x")]);

    // Assert
    assert_eq!(classify_call_versions(&semantic), [still_version], "only the text that stayed still was classified");
}

#[test]
fn insert_text_when_the_text_has_been_still_since_should_classify_the_new_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = sample_language_service();
    fixture.classify_csharp_semantically_with(&semantic);
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    fixture.wait_for_semantic_classifications();

    // Act
    fixture.run("editor.insert-text", &[("text", "x")]);
    fixture.wait_for_semantic_classifications();

    // Assert
    assert_eq!(classify_call_versions(&semantic).last(), Some(&version_of(&fixture)));
}

#[test]
fn open_file_when_the_answer_has_not_come_should_not_ask_again() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = sample_language_service();
    semantic.hold_answers();
    fixture.classify_csharp_semantically_with(&semantic);

    // Act
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    fixture.wait_for_semantic_classifications();
    fixture.wait_for_semantic_classifications();

    // Assert
    assert_eq!(semantic.classify_calls().len(), 1, "one request at a time");
    assert_eq!(semantic.pending_call_count(), 1, "the request is still waiting for its answer");
}

#[test]
fn insert_text_when_a_request_is_pending_should_drop_it_and_ask_for_the_new_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = sample_language_service();
    semantic.hold_answers();
    fixture.classify_csharp_semantically_with(&semantic);
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    fixture.wait_for_semantic_classifications();

    // Act
    fixture.run("editor.insert-text", &[("text", "x")]);
    fixture.wait_for_semantic_classifications();

    // Assert
    assert!(semantic.is_cancelled(0), "the request for the old text was dropped");
    assert_eq!(classify_call_versions(&semantic).last(), Some(&version_of(&fixture)), "the new text was asked for");
    assert_eq!(semantic.pending_call_count(), 1, "one request at a time");
}

#[test]
fn scroll_line_down_when_a_request_is_pending_should_drop_it_and_ask_for_the_lines_now_in_view() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = sample_language_service();
    semantic.hold_answers();
    fixture.classify_csharp_semantically_with(&semantic);
    let text = format!("class First\n{}class Last\n", "x;\n".repeat(300));
    let last_line_start = ByteOffset::new(text.len() - "class Last\n".len());
    fixture.open("Long.cs", &text).expect("the file opens");
    fixture.wait_for_semantic_classifications();

    // Act
    for _ in 0..295 {
        fixture.run("editor.scroll-line-down", &[]);
    }
    fixture.wait_for_semantic_classifications();

    // Assert
    let first_visible = fixture.state().get("firstVisibleLine").and_then(Value::as_u64).unwrap_or_default();
    assert!(first_visible > 1, "the view scrolled to the end of the file");
    assert!(semantic.is_cancelled(0), "the request for the lines out of view was dropped");
    let (_, _, range) = semantic.classify_calls().last().cloned().expect("the editor asked for the semantic classification");
    assert!(range.end > last_line_start, "the lines now in view were asked for: {range:?}");
    assert_eq!(semantic.pending_call_count(), 1, "one request at a time");
}

/// Covers SYNTAX-003.
#[test]
fn open_file_when_the_semantic_answer_comes_should_color_over_the_syntax_pass() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.classify_csharp_with(&sample_classifier());
    fixture.classify_csharp_semantically_with(&sample_language_service());

    // Act
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    fixture.wait_for_classifications();
    fixture.wait_for_semantic_classifications();

    // Assert
    let expected = json!([
        { "line": 1, "spans": [
            { "character": 1, "length": 5, "classification": "keyword" },
            { "character": 7, "length": 5, "classification": "type.record" },
        ] },
        { "line": 3, "spans": [
            { "character": 9, "length": 4, "classification": "variable" },
            { "character": 16, "length": 5, "classification": "field" },
        ] },
    ]);
    assert_eq!(fixture.state().get("classifiedLines"), Some(&expected));
}

/// Covers SYNTAX-003.
#[test]
fn open_file_when_the_semantic_answer_has_not_come_should_show_the_syntax_pass_colors() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.classify_csharp_with(&sample_classifier());
    let semantic = sample_language_service();
    semantic.hold_answers();
    fixture.classify_csharp_semantically_with(&semantic);

    // Act
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    fixture.wait_for_classifications();
    fixture.wait_for_semantic_classifications();

    // Assert
    let expected = json!([
        { "line": 1, "spans": [
            { "character": 1, "length": 5, "classification": "keyword" },
            { "character": 7, "length": 5, "classification": "type.class" },
        ] },
        { "line": 3, "spans": [
            { "character": 9, "length": 4, "classification": "variable" },
            { "character": 16, "length": 5, "classification": "variable" },
        ] },
    ]);
    assert_eq!(fixture.state().get("classifiedLines"), Some(&expected));
}

/// Covers SYNTAX-004.
#[test]
fn insert_text_when_the_line_has_semantic_colors_should_keep_them_until_the_next_answer() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.classify_csharp_with(&sample_classifier());
    let semantic = sample_language_service();
    semantic.hold_answers();
    fixture.classify_csharp_semantically_with(&semantic);
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    fixture.wait_for_classifications();
    fixture.wait_for_semantic_classifications();
    semantic.answer(0);
    fixture.settle();
    let offset = CLASSIFIED_SAMPLE.find("total").expect("the sample has the word");
    fixture.run("editor.set-selection", &[("anchor", &offset.to_string())]);

    // Act
    fixture.run("editor.insert-text", &[("text", "x")]);
    fixture.wait_for_classifications();
    fixture.wait_for_semantic_classifications();
    let before_the_answer = classified_line(&fixture, 3);
    let shelf = ClassifiedSpan { range: ByteOffset::new(6)..ByteOffset::new(11), classification: Classification::TYPE_RECORD };
    semantic.answer_with(1, Ok(ClassificationUpdate { range: ByteOffset::new(0)..ByteOffset::new(fixture.text().len()), spans: vec![shelf] }));
    fixture.settle();

    // Assert
    let edited = json!([
        { "character": 9, "length": 4, "classification": "variable" },
        { "character": 16, "length": 6, "classification": "field" },
    ]);
    assert_eq!(before_the_answer, Some(edited), "the name keeps its semantic color with the letter typed at its start");
    let answered = json!([
        { "character": 9, "length": 4, "classification": "variable" },
        { "character": 17, "length": 5, "classification": "variable" },
    ]);
    assert_eq!(classified_line(&fixture, 3), Some(answered), "the answer knows no such name, which leaves it to the syntax pass");
    let untouched = json!([
        { "character": 1, "length": 5, "classification": "keyword" },
        { "character": 7, "length": 5, "classification": "type.record" },
    ]);
    assert_eq!(classified_line(&fixture, 1), Some(untouched), "a line the edit did not touch keeps its semantic colors");
}

/// Covers SYNTAX-004.
#[test]
fn insert_text_when_lines_below_have_semantic_colors_should_move_them_with_their_lines() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.classify_csharp_with(&sample_classifier());
    let semantic = sample_language_service();
    semantic.hold_answers();
    fixture.classify_csharp_semantically_with(&semantic);
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    fixture.wait_for_classifications();
    fixture.wait_for_semantic_classifications();
    semantic.answer(0);
    fixture.settle();
    fixture.run("editor.set-selection", &[("anchor", "0")]);

    // Act
    fixture.run("editor.insert-text", &[("text", "// note\n")]);
    fixture.wait_for_classifications();
    fixture.wait_for_semantic_classifications();

    // Assert
    let moved = json!([
        { "character": 9, "length": 4, "classification": "variable" },
        { "character": 16, "length": 5, "classification": "field" },
    ]);
    assert_eq!(classified_line(&fixture, 4), Some(moved), "the line moved down with its semantic colors");
}

/// Returns a fake language service that gives the names in the first and last lines of a long sample classifications
/// of their own.
fn long_sample_language_service() -> Arc<FakeLanguageService> {
    let classifier = Arc::new(FakeLanguageService::default());
    classifier.classify_word("First", Classification::new("type.record"));
    classifier.classify_word("Last", Classification::new("type.record"));
    classifier
}

/// Returns the ranges of the text at `version` that classify calls asked for and were not cancelled, merged where
/// they meet or overlap, in order.
fn classified_ranges(classifier: &FakeLanguageService, version: u64) -> Vec<Range<ByteOffset>> {
    let mut ranges: Vec<Range<ByteOffset>> = classifier
        .classify_calls()
        .into_iter()
        .enumerate()
        .filter(|(call, (_, snapshot, _))| snapshot.version().get() == version && !classifier.is_cancelled(*call))
        .map(|(_, (_, _, range))| range)
        .collect();
    ranges.sort_by_key(|range| range.start);
    ranges.into_iter().fold(Vec::new(), |mut merged: Vec<Range<ByteOffset>>, range| {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            Some(_) | None => merged.push(range),
        }
        merged
    })
}

/// Covers SYNTAX-008.
#[test]
fn open_file_when_the_file_is_longer_than_the_view_should_classify_the_whole_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = long_sample_language_service();
    fixture.classify_csharp_semantically_with(&semantic);
    let text = format!("class First\n{}class Last\n", "x;\n".repeat(300));
    let last_line_end = ByteOffset::new(text.len() - "\n".len());

    // Act
    fixture.open("Long.cs", &text).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&semantic);

    // Assert
    let ranges = classified_ranges(&semantic, version_of(&fixture));
    assert!(
        ranges.first().is_some_and(|range| range.start == ByteOffset::new(0) && range.end >= last_line_end),
        "the requests together cover the whole text, out of view too: {ranges:?}"
    );
}

/// Covers SYNTAX-008.
#[test]
fn open_file_when_the_file_is_longer_than_the_view_should_classify_the_rest_after_the_lines_in_view() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = long_sample_language_service();
    fixture.classify_csharp_semantically_with(&semantic);
    let text = format!("class First\n{}class Last\n", "x;\n".repeat(300));
    let last_line_start = ByteOffset::new(text.len() - "class Last\n".len());

    // Act
    fixture.open("Long.cs", &text).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&semantic);

    // Assert
    let ranges: Vec<Range<ByteOffset>> = semantic.classify_calls().into_iter().map(|(_, _, range)| range).collect();
    let reaching_the_last_line = ranges.iter().position(|range| range.end > last_line_start);
    assert!(reaching_the_last_line.is_some_and(|call| call > 0), "a request after the first reaches the last line: {ranges:?}");
}

/// Covers SYNTAX-008.
#[test]
fn answer_when_the_lines_in_view_are_classified_should_ask_for_the_rest_one_request_at_a_time() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = long_sample_language_service();
    semantic.hold_answers();
    fixture.classify_csharp_semantically_with(&semantic);
    let text = format!("class First\n{}class Last\n", "x;\n".repeat(300));
    fixture.open("Long.cs", &text).expect("the file opens");
    fixture.wait_for_semantic_classifications();

    // Act
    semantic.answer(0);
    fixture.wait_for_semantic_classifications();
    fixture.wait_for_semantic_classifications();

    // Assert
    assert_eq!(classify_call_versions(&semantic), [version_of(&fixture); 2], "the rest of the current text is asked for once the lines in view are answered");
    assert_eq!(semantic.pending_call_count(), 1, "one request at a time");
}

/// Covers SYNTAX-008.
#[test]
fn scroll_line_down_when_the_whole_text_is_classified_should_show_the_semantic_colors_of_the_lines_now_in_view() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = long_sample_language_service();
    fixture.classify_csharp_semantically_with(&semantic);
    let text = format!("class First\n{}class Last\n", "x;\n".repeat(300));
    fixture.open("Long.cs", &text).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&semantic);
    semantic.hold_answers();

    // Act
    for _ in 0..295 {
        fixture.run("editor.scroll-line-down", &[]);
    }
    fixture.settle();

    // Assert
    let state = fixture.state();
    let first_visible = state.get("firstVisibleLine").and_then(Value::as_u64).expect("the state has the first visible line");
    let visible_rows = state.get("visibleRowCount").and_then(Value::as_u64).expect("the state has the visible row count");
    assert!(first_visible <= 302 && 302 < first_visible + visible_rows, "the last line is now in view");
    let expected = json!([{ "character": 7, "length": 4, "classification": "type.record" }]);
    assert_eq!(classified_line(&fixture, 302), Some(expected), "the line has its semantic colors with no new answer");
}

/// Covers SYNTAX-008.
#[test]
fn scroll_line_down_when_the_whole_text_is_classified_should_not_ask_again() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = long_sample_language_service();
    fixture.classify_csharp_semantically_with(&semantic);
    let text = format!("class First\n{}class Last\n", "x;\n".repeat(300));
    fixture.open("Long.cs", &text).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&semantic);
    let call_count = semantic.classify_calls().len();

    // Act
    for _ in 0..295 {
        fixture.run("editor.scroll-line-down", &[]);
    }
    fixture.wait_for_semantic_classifications();

    // Assert
    let first_visible = fixture.state().get("firstVisibleLine").and_then(Value::as_u64).unwrap_or_default();
    assert!(first_visible > 1, "the view scrolled to the end of the file");
    assert_eq!(semantic.classify_calls().len(), call_count, "scrolling alone asks nothing once the current text is classified");
}

/// Covers SYNTAX-008.
#[test]
fn insert_text_when_the_file_is_longer_than_the_view_should_classify_the_whole_new_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = long_sample_language_service();
    fixture.classify_csharp_semantically_with(&semantic);
    let text = format!("class First\n{}class Last\n", "x;\n".repeat(300));
    fixture.open("Long.cs", &text).expect("the file opens");
    fixture.wait_for_whole_semantic_classification(&semantic);
    fixture.run("editor.set-selection", &[("anchor", "0")]);

    // Act
    fixture.run("editor.insert-text", &[("text", "x")]);
    fixture.wait_for_whole_semantic_classification(&semantic);

    // Assert
    let last_line_end = ByteOffset::new(fixture.text().len() - "\n".len());
    let ranges = classified_ranges(&semantic, version_of(&fixture));
    assert!(
        ranges.first().is_some_and(|range| range.start == ByteOffset::new(0) && range.end >= last_line_end),
        "the requests for the edited text together cover all of it, out of view too: {ranges:?}"
    );
}

#[test]
fn answer_with_when_the_language_service_fails_should_leave_the_semantic_colors_as_they_are() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.classify_csharp_with(&sample_classifier());
    let semantic = sample_language_service();
    semantic.hold_answers();
    fixture.classify_csharp_semantically_with(&semantic);
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    fixture.wait_for_classifications();
    fixture.wait_for_semantic_classifications();
    semantic.answer(0);
    fixture.settle();
    let brace_end = CLASSIFIED_SAMPLE.find('{').expect("the sample has a brace") + 1;
    fixture.run("editor.set-selection", &[("anchor", &brace_end.to_string())]);
    fixture.run("editor.insert-text", &[("text", " ")]);
    fixture.wait_for_classifications();
    fixture.wait_for_semantic_classifications();
    let before = fixture.state().get("classifiedLines").cloned();

    // Act
    semantic.answer_with(1, Err(LanguageServiceError::Unavailable { reason: "the host stopped".to_owned() }));
    fixture.settle();

    // Assert
    assert_eq!(semantic.classify_calls().len(), 2, "the edit was followed by a second request");
    assert_eq!(fixture.state().get("classifiedLines").cloned(), before, "the failure changes no color");
    let untouched = json!([
        { "character": 9, "length": 4, "classification": "variable" },
        { "character": 16, "length": 5, "classification": "field" },
    ]);
    assert_eq!(classified_line(&fixture, 3), Some(untouched), "the semantic colors of the first answer stay");
}

/// Covers SYNTAX-083; what happens later is in `failed_classification`.
#[test]
fn answer_with_when_the_language_service_fails_should_not_ask_again_at_once() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = sample_language_service();
    semantic.hold_answers();
    fixture.classify_csharp_semantically_with(&semantic);
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    fixture.wait_for_semantic_classifications();

    // Act
    semantic.answer_with(0, Err(LanguageServiceError::Failed { message: "no compilation".to_owned() }));
    fixture.wait_for_classifications();

    // Assert
    assert_eq!(semantic.classify_calls().len(), 1, "the failed request is asked again at the earliest a second later");
}

#[test]
fn insert_text_when_the_last_request_failed_should_ask_again_for_the_new_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = sample_language_service();
    semantic.hold_answers();
    fixture.classify_csharp_semantically_with(&semantic);
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");
    fixture.wait_for_semantic_classifications();
    semantic.answer_with(0, Err(LanguageServiceError::Unavailable { reason: "the host stopped".to_owned() }));
    fixture.settle();

    // Act
    fixture.run("editor.insert-text", &[("text", "x")]);
    fixture.wait_for_semantic_classifications();

    // Assert
    let versions = classify_call_versions(&semantic);
    assert_eq!(versions.len(), 2, "one request for the opened text and one after the change");
    assert_eq!(versions.last(), Some(&version_of(&fixture)));
}

#[test]
fn open_file_when_several_registrations_have_a_language_service_should_use_the_last_that_serves_the_file() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let earlier = sample_language_service();
    let later = sample_language_service();
    fixture.classify_csharp_semantically_with(&earlier);
    fixture.classify_csharp_semantically_with(&later);
    fixture.classify_csharp_with(&sample_classifier());

    // Act
    fixture.open("Shelf.cs", CLASSIFIED_SAMPLE).expect("the file opens");

    // Assert
    assert_eq!(later.opened_documents().len(), 1, "the last registration with a language service serves the file");
    assert!(earlier.opened_documents().is_empty(), "an earlier registration is not used");
}

#[test]
fn open_file_when_no_language_service_serves_the_file_should_open_no_document() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let semantic = sample_language_service();
    fixture.classify_csharp_semantically_with(&semantic);

    // Act
    fixture.open("notes.txt", "class Shelf\n").expect("the file opens");
    fixture.wait_for_semantic_classifications();

    // Assert
    assert!(semantic.opened_documents().is_empty(), "the language service serves C# files only");
    assert_eq!(semantic.classify_calls().len(), 0, "no document, no request");
}

/// Returns a text of our own with the 40 lines `line 1` to `line 40`, each ending in a line feed.
fn numbered_lines() -> String {
    (1..=40).map(|number| format!("line {number}\n")).collect::<Vec<String>>().concat()
}

/// Returns the offset of the start of `line`, counted from 1, in `text`.
fn line_start(text: &str, line: usize) -> usize {
    text.split_inclusive('\n').take(line.saturating_sub(1)).map(str::len).sum()
}

/// Returns the texts of the history list's rows, top to bottom.
fn history_rows(fixture: &EditorFixture) -> Vec<String> {
    let history = fixture.navigation_history();
    history
        .get("rows")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |rows| rows.iter().filter_map(|row| row.get("text").and_then(Value::as_str)).map(str::to_owned).collect())
}

/// Returns the line of the history's current place, counted from 1.
fn current_place_line(fixture: &EditorFixture) -> Option<u64> {
    let history = fixture.navigation_history();
    history.get("rows")?.as_array()?.iter().find(|row| row.get("isCurrent") == Some(&json!(true)))?.get("line")?.as_u64()
}

/// Returns the active document's caret line, counted from 1.
fn caret_line(fixture: &EditorFixture) -> Option<u64> {
    fixture.state().get("caret")?.get("line")?.as_u64()
}

/// Covers NAVHIST-020: a single caret movement that ends 11 or more lines away is a jump, and records the place left
/// and the place reached.
#[test]
fn caret_commands_when_one_movement_ends_far_away_should_record_a_jump() {
    // Arrange
    let numbered = numbered_lines();
    let line_twenty_one = line_start(&numbered, 21).to_string();
    let cases = [
        ("Ctrl+End", "editor.caret-document-end", Vec::new()),
        ("Page Down", "editor.caret-page-down", Vec::new()),
        ("a click 20 lines down", "editor.set-selection", vec![("anchor", line_twenty_one.as_str())]),
    ];

    for (case, command, arguments) in cases {
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("Numbers.txt", &numbered).expect("the file opens");

        // Act
        fixture.run(command, &arguments);

        // Assert
        assert!(caret_line(&fixture) >= Some(12), "case: {case}: the movement goes 11 lines or more");
        assert_eq!(history_rows(&fixture).len(), 2, "case: {case}: {}", fixture.navigation_history());
        assert_eq!(history_rows(&fixture).last().map(String::as_str), Some("Numbers.txt: line 1"), "case: {case}: the place left");
        assert_eq!(current_place_line(&fixture), caret_line(&fixture), "case: {case}: the place reached is current");
    }
}

/// Covers NAVHIST-020: moves of fewer than 11 lines, and a run of arrow key presses however far it goes, are not jumps.
#[test]
fn caret_commands_when_movements_are_short_should_record_nothing() {
    // Arrange
    let numbered = numbered_lines();
    let line_eleven = line_start(&numbered, 11).to_string();
    let cases = [
        ("one Down Arrow", "editor.caret-down", Vec::new(), 1),
        ("a click 10 lines down", "editor.set-selection", vec![("anchor", line_eleven.as_str())], 1),
        ("30 Down Arrows", "editor.caret-down", Vec::new(), 30),
    ];

    for (case, command, arguments, repeat) in cases {
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("Numbers.txt", &numbered).expect("the file opens");

        // Act
        for _ in 0..repeat {
            fixture.run(command, &arguments);
        }

        // Assert
        assert_eq!(history_rows(&fixture), ["Numbers.txt: line 1"], "case: {case}");
    }
}

/// Covers NAVHIST-030 and NAVHIST-031: going back puts a single caret at the place with no selection, and the place
/// the caret was moved to since is where Navigate Forward returns.
#[test]
fn navigate_backward_when_the_caret_jumped_should_put_a_single_caret_back_and_forward_should_return() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let numbered = numbered_lines();
    fixture.open("Numbers.txt", &numbered).expect("the file opens");
    fixture.run("editor.caret-document-end", &[]);
    fixture.run("editor.select-up", &[]);
    fixture.run("editor.select-up", &[]);

    // Act
    let outcome = fixture.run("view.navigate-backward", &[]);
    let after_backward = (caret_line(&fixture), selections(&fixture));
    fixture.run("view.navigate-forward", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(after_backward, (Some(1), vec![(0, 0)]), "a single caret at the place, with no selection");
    let line_thirty_nine = u64::try_from(line_start(&numbered, 39)).unwrap_or(u64::MAX);
    assert_eq!(caret_line(&fixture), Some(39), "the current place was updated to the caret before going back");
    assert_eq!(selections(&fixture), [(line_thirty_nine, line_thirty_nine)]);
}

/// Covers NAVHIST-032: navigating does not change the text, is not on the undo stack and does not mark the document.
#[test]
fn navigate_backward_and_forward_when_run_should_not_edit_the_document() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Numbers.txt", &numbered_lines()).expect("the file opens");
    fixture.run("editor.caret-document-end", &[]);
    let version = fixture.version();

    // Act
    let backward = fixture.run("view.navigate-backward", &[]);
    let forward = fixture.run("view.navigate-forward", &[]);

    // Assert
    assert_eq!((backward, forward), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(fixture.version(), version);
    assert_eq!(fixture.state().get("isModified"), Some(&Value::Bool(false)));
    assert!(matches!(fixture.run("edit.undo", &[]), CommandOutcome::Failed { .. }), "nothing to undo");
}

/// Covers NAVHIST-020: an edit 11 or more lines from the current place records the place of the edit; an edit near it
/// records nothing.
#[test]
fn insert_text_when_the_caret_walked_away_from_the_current_place_should_record_only_a_far_edit() {
    // Arrange
    let cases = [("20 lines down", 20, 2, Some(21)), ("10 lines down", 10, 1, Some(1))];

    for (case, lines_down, expected_count, expected_current_line) in cases {
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("Numbers.txt", &numbered_lines()).expect("the file opens");
        for _ in 0..lines_down {
            fixture.run("editor.caret-down", &[]);
        }

        // Act
        fixture.run("editor.insert-text", &[("text", "x")]);

        // Assert
        assert_eq!(history_rows(&fixture).len(), expected_count, "case: {case}: {}", fixture.navigation_history());
        assert_eq!(current_place_line(&fixture), expected_current_line, "case: {case}");
    }
}

/// Covers NAVHIST-023: text inserted above a place moves the place with its code.
#[test]
fn insert_text_when_lines_are_inserted_above_a_place_should_move_the_place_down_with_its_line() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Numbers.txt", &numbered_lines()).expect("the file opens");
    fixture.run("editor.caret-document-end", &[]);
    fixture.run("view.navigate-backward", &[]);

    // Act
    fixture.run("editor.insert-text", &[("text", "first\nsecond\nthird\n")]);

    // Assert
    let history = fixture.navigation_history();
    assert_eq!(history.pointer("/rows/0/line"), Some(&json!(44)), "the place Navigate Forward goes to followed its line: {history}");
    fixture.run("view.navigate-forward", &[]);
    assert_eq!(caret_line(&fixture), Some(44));
}

/// Covers NAVHIST-012: a row shows the rest of the place's line in the document, trimmed.
#[test]
fn open_file_when_the_caret_was_on_a_field_name_should_show_the_rest_of_its_line_in_the_row() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let text = "class Customer\n{\n    private readonly List<Order> _orders = new();\n}\n";
    fixture.open("Customer.cs", text).expect("the file opens");
    let field = text.find("_orders").map_or_else(String::new, |offset| offset.to_string());
    fixture.run("editor.set-selection", &[("anchor", &field)]);

    // Act
    fixture.open("Order.cs", "class Order\n{\n}\n").expect("the file opens");

    // Assert
    assert_eq!(history_rows(&fixture), ["Order.cs: class Order", "Customer.cs: _orders = new();"]);
}

/// Covers NAVHIST-030: going to a place hidden in a collapsed region expands the region.
#[test]
fn navigate_backward_when_the_place_is_inside_a_collapsed_region_should_expand_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let shelf = fixture.open("Shelf.cs", SAMPLE).expect("the file opens");
    let count = SAMPLE.find("Count").map_or_else(String::new, |offset| offset.to_string());
    fixture.run("editor.set-selection", &[("anchor", &count)]);
    fixture.open("Notes.txt", "notes\n").expect("the file opens");
    fixture.run("edit.toggle-all-outlining", &[("path", &shelf.to_string_lossy())]);

    // Act
    fixture.run("view.navigate-backward", &[]);

    // Assert
    assert_eq!(fixture.active_path(), Some(shelf.to_string_lossy().into_owned()));
    assert_eq!(caret_line(&fixture), Some(7));
    let enclosing: Vec<(u64, bool)> = regions(&fixture).into_iter().filter(|(header, _)| *header < 7).collect();
    assert_eq!(enclosing, [(1, false), (3, false), (5, false)], "every region around line 7 is expanded");
}
