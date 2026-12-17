//! Unit tests for [`EditorModel`].

use proptest::prelude::*;
use rustide_text::{ByteOffset, LineEnding, LineIndex};

use crate::{
    BraceStructureProvider, CopiedText, DisplayRow, EditorModel, EditorSettings, Indentation, Movement, Selection, SelectionMode, StructureProvider, ZoomLevel,
};

/// Returns a model of `text` with line feeds and default settings.
fn model(text: &str) -> EditorModel {
    EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default())
}

/// Returns the model's text.
fn text_of(model: &EditorModel) -> String {
    model.snapshot().to_text()
}

/// Returns a caret at `offset`.
fn caret(offset: usize) -> Selection {
    Selection::caret(ByteOffset::new(offset))
}

/// Returns a model of `text` with its regions found.
fn outlined(text: &str) -> EditorModel {
    let mut editor = model(text);
    let snapshot = editor.snapshot();
    editor.set_regions(BraceStructureProvider.regions(&snapshot), snapshot.version());
    editor
}

#[test]
fn insert_text_when_typing_a_run_should_undo_as_one_step_and_restore_the_selection() {
    // Arrange
    let mut editor = model("ab");
    editor.set_selection(Selection::new(ByteOffset::new(0), ByteOffset::new(1)));

    // Act
    editor.insert_text("x").expect("the edit applies");
    editor.insert_text("y").expect("the edit applies");
    let typed = text_of(&editor);
    let undone = editor.undo().expect("the edit applies");

    // Assert
    assert_eq!(typed, "xyb");
    assert!(undone);
    assert_eq!(text_of(&editor), "ab");
    assert_eq!(editor.selection(), Selection::new(ByteOffset::new(0), ByteOffset::new(1)));
    assert_eq!(editor.redo(), Ok(true));
    assert_eq!((text_of(&editor), editor.selection()), ("xyb".to_owned(), caret(2)));
}

#[test]
fn insert_text_when_the_caret_moves_between_runs_should_undo_them_separately() {
    // Arrange
    let mut editor = model("");
    editor.insert_text("a").expect("the edit applies");
    editor.move_caret(Movement::Left, SelectionMode::Move);
    editor.move_caret(Movement::Right, SelectionMode::Move);

    // Act
    editor.insert_text("b").expect("the edit applies");
    editor.undo().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "a");
    assert!(editor.can_undo() && editor.can_redo());
}

#[test]
fn insert_text_when_pasting_line_breaks_should_use_the_documents_line_ending() {
    // Arrange
    let mut editor = EditorModel::new("", LineEnding::CarriageReturnLineFeed, EditorSettings::default());

    // Act
    editor.insert_text("a\nb\r\nc\rd").expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "a\r\nb\r\nc\r\nd");
    assert_eq!(editor.line_ending(), LineEnding::CarriageReturnLineFeed);
}

#[test]
fn insert_newline_when_the_line_is_indented_should_indent_the_new_line_alike() {
    // Arrange
    let mut editor = model("    call();");
    editor.set_selection(caret(11));

    // Act
    editor.insert_newline().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "    call();\n    ");
    assert_eq!(editor.selection(), caret(16));
    assert_eq!((editor.caret_line(), editor.caret_character_column()), (LineIndex::new(1), 4));
}

#[test]
fn delete_backward_and_forward_when_next_to_a_crlf_should_delete_it_whole() {
    // Arrange
    let mut editor = EditorModel::new("a\r\nb\r\nc", LineEnding::CarriageReturnLineFeed, EditorSettings::default());
    editor.set_selection(caret(3));

    // Act
    editor.delete_backward().expect("the edit applies");
    let after_backward = text_of(&editor);
    editor.move_caret(Movement::Right, SelectionMode::Move);
    editor.delete_forward().expect("the edit applies");

    // Assert
    assert_eq!(after_backward, "ab\r\nc");
    assert_eq!(text_of(&editor), "abc");
}

#[test]
fn delete_when_something_is_selected_should_delete_the_selection() {
    // Arrange
    let mut editor = model("one two three");
    editor.set_selection(Selection::new(ByteOffset::new(7), ByteOffset::new(3)));

    // Act
    editor.delete_forward().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "one three");
    assert_eq!(editor.selection(), caret(3));
}

#[test]
fn delete_word_backward_and_forward_when_inside_text_should_delete_to_the_word_edges() {
    // Arrange
    let mut editor = model("one two three");
    editor.set_selection(caret(8));

    // Act
    editor.delete_word_backward().expect("the edit applies");
    let after_backward = text_of(&editor);
    editor.delete_word_forward().expect("the edit applies");

    // Assert
    assert_eq!(after_backward, "one three");
    assert_eq!(text_of(&editor), "one ");
}

#[test]
fn indent_when_the_selection_spans_lines_should_indent_each_non_empty_line() {
    // Arrange
    let mut editor = model("a\n\nb\nc");
    editor.set_selection(Selection::new(ByteOffset::new(0), ByteOffset::new(5)));

    // Act
    editor.indent().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "    a\n\n    b\nc");
    assert_eq!(editor.selection(), Selection::new(ByteOffset::new(0), ByteOffset::new(13)));
}

#[test]
fn indent_when_the_caret_is_inside_a_line_should_insert_up_to_the_next_stop() {
    // Arrange
    let mut spaces = model("ab");
    spaces.set_selection(caret(1));
    let mut tabs = EditorModel::new("ab", LineEnding::LineFeed, EditorSettings { indentation: Indentation::Tabs, ..EditorSettings::default() });
    tabs.set_selection(caret(1));

    // Act
    spaces.indent().expect("the edit applies");
    tabs.indent().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&spaces), "a   b");
    assert_eq!(text_of(&tabs), "a\tb");
}

#[test]
fn outdent_when_lines_are_indented_should_remove_one_level() {
    // Arrange
    let mut editor = model("      a\n\tb\nc\n  d");
    editor.select_all();

    // Act
    editor.outdent().expect("the edit applies");
    let once = text_of(&editor);
    let mut flat = model("x");
    flat.outdent().expect("the edit applies");

    // Assert
    assert_eq!(once, "  a\nb\nc\nd");
    assert!(!flat.can_undo(), "nothing to outdent makes no undo step");
}

#[test]
fn copy_when_nothing_is_selected_should_copy_the_whole_line_with_its_break() {
    // Arrange
    let mut editor = model("first\nlast");
    editor.set_selection(caret(2));
    let mut last = model("first\nlast");
    last.set_selection(caret(8));

    // Act
    let copied = editor.copy();
    let copied_last = last.copy();

    // Assert
    assert_eq!(copied, CopiedText { text: "first\n".to_owned(), is_whole_line: true });
    assert_eq!(copied_last, CopiedText { text: "last\n".to_owned(), is_whole_line: true });
}

#[test]
fn cut_when_nothing_is_selected_should_remove_the_whole_line() {
    // Arrange
    let mut editor = model("one\ntwo\nthree");
    editor.set_selection(caret(5));
    let mut last = model("one\ntwo");
    last.set_selection(caret(5));

    // Act
    let copied = editor.cut().expect("the edit applies");
    last.cut().expect("the edit applies");

    // Assert
    assert_eq!(copied.text, "two\n");
    assert_eq!(text_of(&editor), "one\nthree");
    assert_eq!(text_of(&last), "one");
}

#[test]
fn paste_when_a_whole_line_is_pasted_with_nothing_selected_should_go_above_the_caret_line() {
    // Arrange
    let mut editor = model("one\ntwo");
    editor.set_selection(caret(5));
    let line = CopiedText { text: "new\n".to_owned(), is_whole_line: true };

    // Act
    editor.paste(&line).expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "one\nnew\ntwo");
    assert_eq!(editor.selection(), caret(9), "the caret stays on its text");
}

#[test]
fn paste_when_text_is_selected_should_replace_the_selection() {
    // Arrange
    let mut editor = model("one two");
    editor.set_selection(Selection::new(ByteOffset::new(0), ByteOffset::new(3)));

    // Act
    editor.paste(&CopiedText { text: "new\n".to_owned(), is_whole_line: true }).expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "new\n two");
}

#[test]
fn cut_lines_and_delete_lines_when_called_should_remove_the_touched_lines() {
    // Arrange
    let mut editor = model("one\ntwo\nthree\nfour");
    editor.set_selection(Selection::new(ByteOffset::new(5), ByteOffset::new(9)));

    // Act
    let copied = editor.cut_lines().expect("the edit applies");
    let after_cut = text_of(&editor);
    editor.move_caret(Movement::DocumentEnd, SelectionMode::Move);
    editor.delete_lines().expect("the edit applies");

    // Assert
    assert_eq!(copied, CopiedText { text: "two\nthree\n".to_owned(), is_whole_line: true });
    assert_eq!(after_cut, "one\nfour");
    assert_eq!(text_of(&editor), "one");
}

#[test]
fn move_caret_when_extending_should_keep_the_anchor_and_clear_selection_should_keep_the_caret() {
    // Arrange
    let mut editor = model("one two\nthree");
    editor.set_selection(caret(4));

    // Act
    editor.move_caret(Movement::WordRight, SelectionMode::Extend);
    editor.move_caret(Movement::Down, SelectionMode::Extend);
    let extended = editor.selection();
    editor.clear_selection();

    // Assert
    assert_eq!(extended, Selection::new(ByteOffset::new(4), ByteOffset::new(13)));
    assert_eq!(editor.selection(), caret(13));
}

#[test]
fn move_caret_when_moving_left_or_right_over_a_selection_should_collapse_it_to_its_edge() {
    // Arrange
    let mut editor = model("abcdef");
    editor.set_selection(Selection::new(ByteOffset::new(4), ByteOffset::new(2)));
    let mut right = editor.clone();

    // Act
    editor.move_caret(Movement::Left, SelectionMode::Move);
    right.move_caret(Movement::Right, SelectionMode::Move);

    // Assert
    assert_eq!((editor.selection(), right.selection()), (caret(2), caret(4)));
}

#[test]
fn move_caret_when_moving_up_and_down_should_keep_the_goal_column() {
    // Arrange
    let mut editor = model("long line\nab\nanother line");
    editor.set_selection(caret(7));

    // Act
    editor.move_caret(Movement::Down, SelectionMode::Move);
    let on_short = editor.selection();
    editor.move_caret(Movement::Down, SelectionMode::Move);

    // Assert
    assert_eq!(on_short, caret(12));
    assert_eq!(editor.selection(), caret(20));
}

#[test]
fn move_caret_when_home_is_pressed_twice_should_go_to_the_first_character_then_the_line_start() {
    // Arrange
    let mut editor = model("    code");
    editor.move_caret(Movement::LineEnd, SelectionMode::Move);

    // Act
    editor.move_caret(Movement::LineStart, SelectionMode::Move);
    let first = editor.selection();
    editor.move_caret(Movement::LineStart, SelectionMode::Move);

    // Assert
    assert_eq!((first, editor.selection()), (caret(4), caret(0)));
}

#[test]
fn move_caret_when_moving_across_the_document_should_reach_its_ends_and_pages() {
    // Arrange
    let mut editor = model("a\nb\nc\nd\ne");

    // Act
    editor.move_caret(Movement::PageDown(3), SelectionMode::Move);
    let paged_down = editor.caret_line();
    editor.move_caret(Movement::PageDown(30), SelectionMode::Move);
    let paged_past_end = editor.caret_line();
    editor.move_caret(Movement::PageUp(2), SelectionMode::Move);
    let paged_up = editor.caret_line();
    editor.move_caret(Movement::Row(DisplayRow::new(1)), SelectionMode::Move);
    let to_row = editor.caret_line();
    editor.move_caret(Movement::DocumentEnd, SelectionMode::Move);
    let end = editor.selection();
    editor.move_caret(Movement::DocumentStart, SelectionMode::Move);

    // Assert
    assert_eq!([paged_down, paged_past_end, paged_up, to_row].map(LineIndex::get), [3, 4, 2, 1]);
    assert_eq!((end, editor.selection()), (caret(9), caret(0)));
}

#[test]
fn move_caret_when_a_region_is_collapsed_should_step_over_its_hidden_lines() {
    // Arrange
    let mut editor = outlined("a {\n    b;\n    c;\n}\nd");
    editor.toggle_outlining_at_line(LineIndex::new(0));

    // Act
    editor.move_caret(Movement::Down, SelectionMode::Move);
    let below = editor.caret_line();
    editor.move_caret(Movement::Up, SelectionMode::Move);
    let above = editor.caret_line();
    editor.move_caret(Movement::LineEnd, SelectionMode::Move);
    editor.move_caret(Movement::Right, SelectionMode::Move);

    // Assert
    assert_eq!((below, above), (LineIndex::new(4), LineIndex::new(0)));
    assert_eq!(editor.selection(), caret(19), "moving right from the header line skips to the end of the collapsed row");
}

#[test]
fn select_word_line_and_all_when_called_should_select_the_expected_text() {
    // Arrange
    let mut editor = model("call(name);\nnext");

    // Act
    editor.select_word_at(ByteOffset::new(6));
    let word = editor.selection();
    editor.select_line_at(ByteOffset::new(3));
    let line = editor.selection();
    editor.select_all();

    // Assert
    assert_eq!(word, Selection::new(ByteOffset::new(5), ByteOffset::new(9)));
    assert_eq!(line, Selection::new(ByteOffset::new(0), ByteOffset::new(12)));
    assert_eq!(editor.selection(), Selection::new(ByteOffset::new(0), ByteOffset::new(16)));
}

#[test]
fn set_selection_when_inside_a_character_should_floor_to_its_start() {
    // Arrange
    let mut editor = model("\u{e9}x");

    // Act
    editor.set_selection(Selection::new(ByteOffset::new(1), ByteOffset::new(99)));

    // Assert
    assert_eq!(editor.selection(), Selection::new(ByteOffset::new(0), ByteOffset::new(3)));
}

#[test]
fn is_modified_when_saved_then_edited_and_undone_should_track_the_saved_state() {
    // Arrange
    let mut editor = model("text");
    let fresh = editor.is_modified();
    editor.insert_text("a").expect("the edit applies");
    let edited = editor.is_modified();
    editor.mark_saved();
    let saved = editor.is_modified();

    // Act
    editor.undo().expect("the edit applies");

    // Assert
    assert_eq!([fresh, edited, saved, editor.is_modified()], [false, true, false, true]);
    assert_eq!(model("x").undo(), Ok(false));
    assert_eq!(model("x").redo(), Ok(false));
}

#[test]
fn set_regions_when_found_in_an_older_version_should_map_them_forward() {
    // Arrange
    let mut editor = model("a {\n    b;\n}\n");
    let old = editor.snapshot();
    editor.insert_text("// first\n").expect("the edit applies");

    // Act
    editor.set_regions(BraceStructureProvider.regions(&old), old.version());

    // Assert
    let snapshot = editor.snapshot();
    let headers: Vec<usize> = editor.outlining().regions().iter().map(|region| region.header_line(&snapshot).get()).collect();
    assert_eq!(headers, [1]);
}

#[test]
fn toggle_outlining_when_the_caret_is_inside_should_collapse_and_keep_the_caret_visible() {
    // Arrange
    let mut editor = outlined("a {\n    b;\n}\nc");
    editor.set_selection(caret(8));

    // Act
    let toggled = editor.toggle_outlining_expansion();

    // Assert
    assert!(toggled);
    assert_eq!(editor.selection(), caret(3), "the caret moves to the end of the header line");
    assert_eq!(editor.outlining().display_map().row_count(), 2);
}

#[test]
fn toggle_all_and_stop_outlining_when_called_should_set_every_region() {
    // Arrange
    let mut editor = outlined("a {\n}\nb {\n}\n");

    // Act
    editor.toggle_all_outlining();
    let collapsed_rows = editor.outlining().display_map().row_count();
    editor.stop_outlining();
    let stopped = (editor.outlining().display_map().row_count(), editor.settings().should_show_outlining);
    editor.start_outlining();

    // Assert
    assert_eq!(collapsed_rows, 3);
    assert_eq!(stopped, (5, false));
    assert!(editor.settings().should_show_outlining);
    assert!(!editor.toggle_outlining_at_line(LineIndex::new(4)));
}

#[test]
fn set_zoom_when_called_should_change_only_the_zoom() {
    // Arrange
    let mut editor = model("text");

    // Act
    editor.set_zoom(ZoomLevel::NORMAL.zoomed_in());

    // Assert
    assert_eq!(editor.zoom(), ZoomLevel::new(150));
    assert_eq!(text_of(&editor), "text");
    assert_eq!(editor.version(), editor.snapshot().version());
}

/// An editing action the property test applies.
#[derive(Debug, Clone)]
enum Action {
    /// Places the caret at a fraction of the text, in thousandths.
    Place(usize),
    /// Types a character.
    Type(char),
    /// Starts a new line.
    Newline,
    /// Deletes backward.
    Backspace,
    /// Deletes forward a word.
    DeleteWord,
    /// Indents.
    Indent,
    /// Outdents.
    Outdent,
    /// Cuts.
    Cut,
}

/// Returns a run of editing actions.
fn actions() -> impl Strategy<Value = Vec<Action>> {
    let action = prop_oneof![
        (0_usize..=1000).prop_map(Action::Place),
        prop::char::any().prop_map(Action::Type),
        Just(Action::Newline),
        Just(Action::Backspace),
        Just(Action::DeleteWord),
        Just(Action::Indent),
        Just(Action::Outdent),
        Just(Action::Cut),
    ];
    prop::collection::vec(action, 0..40)
}

/// Applies `action` to `editor`.
fn apply(editor: &mut EditorModel, action: &Action) -> Result<(), crate::EditorError> {
    match action {
        Action::Place(thousandths) => {
            editor.set_selection(Selection::caret(ByteOffset::new(editor.snapshot().length().get() * thousandths / 1000)));
            Ok(())
        }
        Action::Type(character) => editor.insert_text(&character.to_string()),
        Action::Newline => editor.insert_newline(),
        Action::Backspace => editor.delete_backward(),
        Action::DeleteWord => editor.delete_word_forward(),
        Action::Indent => editor.indent(),
        Action::Outdent => editor.outdent(),
        Action::Cut => editor.cut().map(|_| ()),
    }
}

proptest! {
    #[test]
    fn undo_when_every_action_is_undone_should_restore_the_text_and_redo_should_replay_it(text in "[a-z {}\n\t]{0,60}", actions in actions()) {
        // Arrange
        let mut editor = outlined(&text);
        for action in &actions {
            apply(&mut editor, action).expect("every action applies");
        }
        let edited = text_of(&editor);

        // Act
        while editor.undo().expect("undo applies") {}
        let restored = text_of(&editor);
        while editor.redo().expect("redo applies") {}

        // Assert
        prop_assert_eq!(restored, text);
        prop_assert_eq!(text_of(&editor), edited);
        let snapshot = editor.snapshot();
        prop_assert!(editor.outlining().regions().iter().all(|region| region.is_valid_in(&snapshot)));
    }
}

#[test]
fn mark_saved_at_when_edited_during_the_save_should_stay_modified_until_undone_to_the_point() {
    // Arrange
    let mut editor = model("text");
    editor.insert_text("a").expect("the edit applies");
    let point = editor.save_point();
    editor.insert_text("\n").expect("the edit applies");

    // Act
    editor.mark_saved_at(point);
    let after_save = editor.is_modified();
    editor.undo().expect("the undo applies");

    // Assert
    assert!(after_save);
    assert!(!editor.is_modified());
}
