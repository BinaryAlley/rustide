//! Integration tests for the text editor, driven through its commands as automation drives it (AGENTS.md rule 62).

use std::{fs, sync::Arc};

use rustide_commands::CommandOutcome;
use rustide_syntax::{Classification, fixtures::FakeClassifier};
use rustide_text::{ByteOffset, TextChange};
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
    assert_eq!(caret_after_collapse, (41, 41), "EDITOR-095: the caret moves out of the hidden text, to the start of the header line");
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
fn selections(fixture: &EditorFixture) -> Vec<(u64, u64)> {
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
