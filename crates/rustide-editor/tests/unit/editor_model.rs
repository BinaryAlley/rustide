//! Unit tests for [`EditorModel`].

use std::{fmt::Debug, ops::Range};

use proptest::prelude::*;
use rustide_language::{Accessibility, CompletionItemKind};
use rustide_syntax::{Classification, ClassificationUpdate, ClassifiedSpan};
use rustide_text::{Bias, ByteOffset, LineEnding, LineIndex, ReversibleEdits, TextChange, TextEdit, TextError, TextVersion};

use crate::{
    BraceStructureProvider, BracketPair, CommentAction, CopiedText, DisplayRow, EditorModel, EditorSettings, Indentation, InvisibleCharacters, LetterCase,
    Movement, NavigationMember, NavigationOutline, NavigationType, OpeningBraceStyle, PaneCarets, RegionIndex, Selection, SelectionMode, Selections,
    StructureProvider, VirtualSpace, ZoomLevel, editor_model::moved_before_insertions, text_columns,
};

/// A change of the text while a pane's carets are kept: what the case is called, the start and the end of the text that is replaced, what replaces it, and
/// the anchor and head of the kept selection before and after.
type KeptCaretsCase = (&'static str, usize, usize, &'static str, (usize, usize), (usize, usize));

/// A case of indenting: what it is about, the text, the anchors and heads of the selections, and the text after indenting and after outdenting again.
type IndentedText = (&'static str, &'static str, &'static [(usize, usize)], &'static str, &'static str);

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

/// Returns a model of `text` with a selection from each anchor to each head in `carets`, the last one primary.
fn with_carets(text: &str, carets: &[(usize, usize)]) -> EditorModel {
    let mut editor = model(text);
    let selections = carets.iter().map(|(anchor, head)| Selection::new(ByteOffset::new(*anchor), ByteOffset::new(*head)));
    editor.set_selections(&Selections::from_selections(selections, carets.len().saturating_sub(1)));
    editor
}

/// Returns how far each caret stands past its line's end.
fn virtual_heads_of(model: &EditorModel) -> Vec<usize> {
    model.selections().virtual_spaces().map(|space| space.head).collect()
}

/// Returns every selection of the model as its anchor and head.
fn carets_of(model: &EditorModel) -> Vec<(usize, usize)> {
    model.selections().all().map(|selection| (selection.anchor.get(), selection.head.get())).collect()
}

/// Returns the selections of `carets` in the text of `model` as it is now, each as its anchor and head.
fn carets_of_pane(model: &EditorModel, carets: &PaneCarets) -> Vec<(usize, usize)> {
    model.selections_of(carets).all().map(|selection| (selection.anchor.get(), selection.head.get())).collect()
}

/// Covers CONVENTION-030 and CONVENTION-031: what is typed from then on follows, the text does not, and lines are measured with the new tabs.
#[test]
fn set_indentation_when_it_differs_should_count_for_what_is_typed_and_measured_from_then_on() {
    // Arrange
    let mut editor = model("\tab\n");
    let measured = editor.widest_columns();

    // Act
    editor.set_indentation(8, 2, Indentation::Tabs);

    // Assert
    assert_eq!((text_of(&editor).as_str(), editor.is_modified(), editor.can_undo()), ("\tab\n", false, false));
    assert_eq!((measured, editor.widest_columns()), (6, 10));
    let settings = editor.settings();
    assert_eq!((settings.tab_size, settings.indent_size, settings.indentation), (8, 2, Indentation::Tabs));
}

/// Covers CONVENTION-031: a level of 3 columns with tabs of 6, for a caret, several carets, an empty line and selected lines.
#[test]
fn indent_and_outdent_when_a_level_is_not_as_wide_as_a_tab_should_write_tabs_and_spaces() {
    let cases: [IndentedText; 6] = [
        ("at the start of a line", "a", &[(0, 0)], "   a", "a"),
        ("after a level", "   a", &[(3, 3)], "\ta", "   a"),
        ("after text", "ab", &[(1, 1)], "a  b", "a  b"),
        ("two carets in the same white space", "    a", &[(1, 1), (2, 2)], "       a", "    a"),
        ("on an empty line below a level", "   a\n", &[(5, 5)], "   a\n\t", "   a\n   "),
        ("selected lines", "a\n\n   b\n\tc", &[(0, 9)], "   a\n\n\tb\n\t   c", "a\n\n   b\n\tc"),
    ];
    for (case, text, carets, indented, outdented) in cases {
        // Arrange
        let mut editor = model(text);
        editor.set_indentation(6, 3, Indentation::Tabs);
        match with_carets(text, carets).selections() {
            // Only a single caret is placed at the indentation that an empty line needs (EDITOR-130).
            single if single.is_single() => editor.set_selection(single.primary()),
            several => editor.set_selections(several),
        }

        // Act
        editor.indent().expect("the edit applies");
        let after_indent = text_of(&editor);
        editor.outdent().expect("the edit applies");

        // Assert
        assert_eq!((after_indent.as_str(), text_of(&editor).as_str()), (indented, outdented), "{case}");
    }
}

/// Covers CONVENTION-030: a caret that stands at the indentation of an empty line goes to the new one.
#[test]
fn set_indentation_when_a_caret_stands_past_the_end_of_an_empty_line_should_place_it_anew() {
    // Arrange
    let mut editor = model("\ta\n\n");
    editor.set_selection(caret(3));
    let before = virtual_heads_of(&editor);

    // Act
    editor.set_indentation(8, 8, Indentation::Tabs);

    // Assert
    assert_eq!((before, virtual_heads_of(&editor)), (vec![4], vec![8]));
    editor.insert_text("x").expect("the edit applies");
    assert_eq!(text_of(&editor), "\ta\n\tx\n");
}

/// Covers CONVENTION-031: a large step brings back what was worked out before it, which was measured with other tabs.
#[test]
fn undo_when_the_tabs_changed_since_a_large_step_should_measure_the_lines_again() {
    // Arrange
    let mut editor = model(&"\ta\n".repeat(2_000));
    let edits = (0..2_000).map(|line| TextEdit::insert(ByteOffset::new(3 * line + 2), "b")).collect();
    editor.change_text(edits, "Replace All").expect("the edits are valid");

    // Act
    editor.set_indentation(8, 8, Indentation::Tabs);
    let changed = editor.widest_columns();
    let undone = editor.undo();

    // Assert
    assert_eq!((changed, undone, editor.widest_columns()), (10, Ok(true), 9));
}

/// Covers CONVENTION-042 and CONVENTION-043: the step keeps carets that stand past the end of their line.
#[test]
fn put_tidying_when_carets_stand_past_the_end_of_lines_should_leave_them_there() {
    // Arrange
    let mut editor = model("  a  \n\n  b");
    editor.set_selection(caret(6));
    let before = (carets_of(&editor), virtual_heads_of(&editor));
    let edits = vec![TextEdit::delete(ByteOffset::new(3)..ByteOffset::new(5)), TextEdit::insert(ByteOffset::new(10), "\n")];
    let change = editor.text_to_change().change(edits).expect("the edits are valid");

    // Act
    let step = editor.put_tidying(change, "Tidy");

    // Assert
    assert!(step.is_ok_and(|made| made.is_some()));
    assert_eq!(before, (vec![(6, 6)], vec![2]));
    assert_eq!((text_of(&editor).as_str(), carets_of(&editor), virtual_heads_of(&editor)), ("  a\n\n  b\n", vec![(4, 4)], vec![2]));
    assert_eq!((editor.undo(), text_of(&editor).as_str()), (Ok(true), "  a  \n\n  b"));
}

/// Covers CONVENTION-042: a caret at the end of the text stays before the line break that is added there.
#[test]
fn put_tidying_when_the_caret_is_at_the_end_should_leave_it_before_the_new_line_break() {
    // Arrange
    let mut editor = with_carets("a", &[(0, 1)]);
    let change = editor.text_to_change().change(vec![TextEdit::insert(ByteOffset::new(1), "\n")]).expect("the edit is valid");

    // Act
    let step = editor.put_tidying(change, "Tidy");

    // Assert
    assert!(step.is_ok_and(|made| made.is_some()));
    assert_eq!((text_of(&editor).as_str(), carets_of(&editor)), ("a\n", vec![(0, 1)]));
}

/// Covers CONVENTION-044: a change that was worked out for another text is refused.
#[test]
fn put_tidying_when_the_text_changed_meanwhile_should_refuse() {
    // Arrange
    let mut editor = model("a ");
    let change = editor.text_to_change().change(vec![TextEdit::delete(ByteOffset::new(1)..ByteOffset::new(2))]).expect("the edit is valid");
    editor.insert_text("x").expect("the edit applies");

    // Act
    let step = editor.put_tidying(change, "Tidy");

    // Assert
    assert_eq!((step, text_of(&editor).as_str()), (Err(crate::EditorError::ChangeOutdated), "xa "));
}

#[test]
fn set_selection_with_goal_when_the_line_is_shorter_should_keep_the_column_for_the_next_one() {
    // Arrange
    let mut model = model("ab\nabcdef");

    // Act
    model.set_selection_with_goal(caret(2), 5);

    // Assert
    assert_eq!((model.selection(), model.goal_column()), (caret(2), 5));
    model.move_caret(Movement::Down, SelectionMode::Move);
    assert_eq!(model.selection(), caret(8));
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

/// Covers EDITOR-066 and EDITOR-130.
#[test]
fn insert_newline_when_the_line_is_indented_should_leave_the_new_line_empty_with_the_caret_at_its_indentation() {
    // Arrange
    let mut editor = model("    call();");
    editor.set_selection(caret(11));

    // Act
    editor.insert_newline().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "    call();\n");
    assert_eq!(editor.selection(), caret(12));
    assert_eq!(virtual_heads_of(&editor), [4]);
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

/// Covers EDITOR-065 with several carets: what two of them would delete goes once.
#[test]
fn delete_word_forward_when_a_caret_is_at_a_line_end_should_join_the_next_lines_text() {
    // Arrange
    let cases = [
        ("one caret", vec![(3, 3)], "onetwo\n  three", vec![(3, 3)]),
        ("a caret in the indentation too", vec![(3, 3), (5, 5)], "onetwo\n  three", vec![(3, 3)]),
        ("a caret at each line's end", vec![(3, 3), (10, 10)], "onetwothree", vec![(3, 3), (6, 6)]),
    ];

    for (case, carets, expected, expected_carets) in cases {
        let mut editor = with_carets("one\n   two\n  three", &carets);

        // Act
        editor.delete_word_forward().expect("the edit applies");

        // Assert
        assert_eq!((text_of(&editor).as_str(), carets_of(&editor)), (expected, expected_carets), "case: {case}");
    }
}

/// Covers EDITOR-065 with several carets: at the start of a line the last word of the line before goes too, and what two carets would delete goes once.
#[test]
fn delete_word_backward_when_a_caret_is_at_a_line_start_should_delete_the_word_before_the_line_break() {
    // Arrange
    let cases = [
        ("one caret", vec![(8, 8)], "one three\nfour", vec![(4, 4)]),
        ("a caret behind that word too", vec![(7, 7), (8, 8)], "one three\nfour", vec![(4, 4)]),
        ("a caret at each line's start", vec![(8, 8), (14, 14)], "one four", vec![(4, 4)]),
    ];

    for (case, carets, expected, expected_carets) in cases {
        let mut editor = with_carets("one two\nthree\nfour", &carets);

        // Act
        editor.delete_word_backward().expect("the edit applies");

        // Assert
        assert_eq!((text_of(&editor).as_str(), carets_of(&editor)), (expected, expected_carets), "case: {case}");
    }
}

/// Returns a model of `text` in which `pieces` are classified, each with its start and its end.
fn with_pieces(text: &str, pieces: &[(usize, usize, Classification)]) -> EditorModel {
    let mut editor = model(text);
    let spans = pieces
        .iter()
        .map(|(start, end, classification)| ClassifiedSpan { range: ByteOffset::new(*start)..ByteOffset::new(*end), classification: *classification });
    let update = ClassificationUpdate { range: ByteOffset::new(0)..editor.snapshot().length(), spans: spans.collect() };
    editor.apply_classification_update(update, editor.version());
    editor
}

/// Covers EDITOR-065: a bracket of the language goes by itself and an operator as a whole, and what is no sign of the language goes as a run.
#[test]
fn delete_word_backward_when_signs_are_classified_should_delete_one_sign_of_the_language() {
    // Arrange
    let (sign, operator) = (Classification::PUNCTUATION, Classification::OPERATOR);
    let (comment, string) = (Classification::new("comment"), Classification::new("string"));
    let cases = [
        ("brackets", "Run();", vec![(3, 4, sign), (4, 5, sign), (5, 6, sign)], 6, "Run()"),
        ("brackets in one piece", "Run();", vec![(3, 6, sign)], 6, "Run()"),
        ("an operator", "a++;", vec![(1, 3, operator), (3, 4, sign)], 3, "a;"),
        ("the first half of an operator", "a++;", vec![(1, 3, operator), (3, 4, sign)], 2, "a+;"),
        ("spaces behind a bracket", "Run()  x", vec![(3, 4, sign), (4, 5, sign)], 7, "Run(x"),
        ("a comment", "// Run();", vec![(0, 9, comment)], 9, "// Run"),
        ("a comment right behind code", "a;//", vec![(1, 2, sign), (2, 4, comment)], 4, "a;"),
        ("quotes behind a bracket", "Run(\"\")", vec![(3, 4, sign), (4, 6, string), (6, 7, sign)], 6, "Run()"),
        ("nothing classified", "Run();", vec![], 6, "Run"),
        ("the start of a line", "Run();\nx", vec![(3, 4, sign), (4, 5, sign), (5, 6, sign)], 7, "Run()x"),
        ("a word", "a.Run", vec![(1, 2, operator)], 5, "a."),
    ];

    for (case, text, pieces, offset, expected) in cases {
        let mut editor = with_pieces(text, &pieces);
        editor.set_selection(caret(offset));

        // Act
        editor.delete_word_backward().expect("the edit applies");

        // Assert
        assert_eq!(text_of(&editor), expected, "case: {case}");
    }
}

/// Covers EDITOR-065: Ctrl+Delete has the same signs as Ctrl+Backspace, and takes the spaces behind the last one.
#[test]
fn delete_word_forward_when_signs_are_classified_should_delete_one_sign_of_the_language() {
    // Arrange
    let (sign, operator) = (Classification::PUNCTUATION, Classification::OPERATOR);
    let (comment, string) = (Classification::new("comment"), Classification::new("string"));
    let cases = [
        ("brackets", "Run();", vec![(3, 4, sign), (4, 5, sign), (5, 6, sign)], 3, "Run);"),
        ("brackets in one piece", "Run();", vec![(3, 6, sign)], 3, "Run);"),
        ("the last sign with spaces behind it", "Run()  x", vec![(3, 4, sign), (4, 5, sign)], 4, "Run(x"),
        ("a sign before the last", "Run()  x", vec![(3, 4, sign), (4, 5, sign)], 3, "Run)  x"),
        ("an operator", "a++;", vec![(1, 3, operator), (3, 4, sign)], 1, "a;"),
        ("the second half of an operator", "a++;", vec![(1, 3, operator), (3, 4, sign)], 2, "a+;"),
        ("a comment", "// Run();", vec![(0, 9, comment)], 6, "// Run"),
        ("quotes before a bracket", "Run(\"\")", vec![(3, 4, sign), (4, 6, string), (6, 7, sign)], 4, "Run()"),
        ("nothing classified", "Run();", vec![], 3, "Run"),
        ("the end of a line", "x\n  ();", vec![(4, 5, sign), (5, 6, sign), (6, 7, sign)], 1, "x();"),
    ];

    for (case, text, pieces, offset, expected) in cases {
        let mut editor = with_pieces(text, &pieces);
        editor.set_selection(caret(offset));

        // Act
        editor.delete_word_forward().expect("the edit applies");

        // Assert
        assert_eq!(text_of(&editor), expected, "case: {case}");
    }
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

/// Covers EDITOR-143: the text stays as it is, and what is indented afterwards gets the new kind.
#[test]
fn set_indentation_when_the_text_has_the_other_kind_should_change_only_what_is_written_next() {
    // Arrange
    let mut editor = model("    a");
    editor.set_selection(caret(0));

    // Act
    editor.set_indentation(4, 4, Indentation::Tabs);
    let unchanged = text_of(&editor);
    editor.indent().expect("the edit applies");

    // Assert
    assert_eq!((unchanged.as_str(), editor.settings().indentation), ("    a", Indentation::Tabs));
    assert_eq!(text_of(&editor), "\t    a");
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
fn set_region_index_when_a_region_is_collapsed_should_keep_it_collapsed_whichever_version_the_index_is_of() {
    for (case, typed) in [("the current version", ""), ("an older version", "// first\n")] {
        // Arrange
        let mut editor = outlined("a {\n    b;\n}\nc {\n    d;\n}\n");
        let old = editor.snapshot();
        let index = RegionIndex::new(BraceStructureProvider.regions(&old), &old);
        editor.toggle_outlining_at_line(LineIndex::new(3));
        editor.set_selection(caret(0));
        editor.insert_text(typed).expect("the edit applies");
        let added_lines = editor.snapshot().line_count() - old.line_count();

        // Act
        editor.set_region_index(index);

        // Assert
        let snapshot = editor.snapshot();
        let outlining = editor.outlining();
        let headers: Vec<(usize, bool)> =
            outlining.regions().iter().map(|region| (region.header_line(&snapshot).get(), outlining.is_collapsed(&region))).collect();
        assert_eq!(headers, [(added_lines, false), (added_lines + 3, true)], "case: {case}");
        assert_eq!(editor.outlining().regions().version(), editor.version(), "case: {case}");
    }
}

#[test]
fn expand_to_containing_block_when_the_caret_is_at_an_end_of_the_block_should_select_it() {
    let text = "a {\n    b;\n}\n";
    for offset in [2, 5, 12] {
        // Arrange
        let mut editor = outlined(text);
        editor.set_selection(caret(offset));

        // Act
        let has_expanded = editor.expand_to_containing_block();

        // Assert
        assert!(has_expanded, "case: the caret at {offset}");
        assert_eq!(editor.selection().range(), ByteOffset::new(2)..ByteOffset::new(12), "case: the caret at {offset}");
    }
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
    assert_eq!(editor.selection(), caret(0), "EDITOR-095: the caret moves to the start of the collapsed line");
    assert_eq!(editor.outlining().display_map().row_count(), 2);
}

#[test]
fn toggle_outlining_when_a_selection_reaches_into_the_region_should_clear_it() {
    // Arrange
    let mut editor = outlined("c\na {\n    b;\n}\n");
    editor.set_selection(Selection::new(ByteOffset::new(0), ByteOffset::new(10)));

    // Act
    let toggled = editor.toggle_outlining_at_line(LineIndex::new(1));

    // Assert
    assert!(toggled);
    assert_eq!(editor.selection(), caret(2), "EDITOR-095: the selection is cleared");
}

#[test]
fn toggle_outlining_when_the_selection_is_outside_should_keep_it() {
    // Arrange
    let mut editor = outlined("c\na {\n    b;\n}\n");
    editor.set_selection(Selection::new(ByteOffset::new(0), ByteOffset::new(1)));

    // Act
    editor.toggle_outlining_at_line(LineIndex::new(1));

    // Assert
    assert_eq!(editor.selection(), Selection::new(ByteOffset::new(0), ByteOffset::new(1)));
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

/// Covers EDITOR-060: the part that the character after the place is in, the last one at the end of the line, and what separates parts by itself.
#[test]
fn select_word_part_at_when_a_name_has_parts_should_select_the_one_at_the_place() {
    // Arrange
    let text = "a.ReadXMLFile__name2 = \u{c9}t\u{e9}Ma\nlast";
    let cases = [
        ("the start of a name", "ReadXML", 0, "Read"),
        ("the last letter of a part", "dXML", 0, "Read"),
        ("the first letter of a part", "XML", 0, "XML"),
        ("the last capital before another part", "LFile", 0, "XML"),
        ("the capital that starts a part", "File", 0, "File"),
        ("what is between two parts", "__name", 1, "__"),
        ("a digit", "2 =", 0, "name2"),
        ("a letter that takes two bytes", "\u{e9}Ma", 0, "\u{c9}t\u{e9}"),
        ("inside a letter that takes two bytes", "\u{e9}Ma", 1, "\u{c9}t\u{e9}"),
        ("the end of a line", "\nlast", 0, "Ma"),
        ("punctuation", ".Read", 0, "."),
        ("a space", " =", 0, " "),
        ("a name without parts", "ast", 0, "last"),
        ("the end of the text", "last", 4, "last"),
    ];

    for (case, at, inside, expected) in cases {
        let mut editor = model(text);
        let place = text.find(at).expect("the text has the place") + inside;

        // Act
        editor.select_word_part_at(ByteOffset::new(place));

        // Assert
        let selected = editor.selection().range();
        assert_eq!(text.get(selected.start.get()..selected.end.get()), Some(expected), "{case}");
    }
}

/// Covers EDITOR-060.
#[test]
fn select_word_part_at_when_there_is_no_text_should_select_nothing() {
    // Arrange
    let mut editor = model("");

    // Act
    editor.select_word_part_at(ByteOffset::new(3));

    // Assert
    assert_eq!(editor.selection(), caret(0));
}

/// Covers EDITOR-020.
#[test]
fn show_and_hide_structure_guides_when_called_should_change_nothing_but_the_guides() {
    // Arrange
    let mut editor = outlined("a {\n}\n");
    let shown = *editor.settings();

    // Act
    editor.hide_structure_guides();
    let hidden = *editor.settings();
    editor.show_structure_guides();

    // Assert
    assert_eq!(hidden, EditorSettings { should_show_structure_guides: false, ..shown });
    assert_eq!(*editor.settings(), EditorSettings { should_show_structure_guides: true, ..shown });
}

#[test]
fn collapse_as_in_when_a_new_model_takes_the_place_of_the_same_text_should_collapse_the_same_regions_before_its_own_are_found() {
    // Arrange
    let text = "a {\n    b;\n}\nc {\n    d;\n}\n";
    let mut before = outlined(text);
    before.toggle_outlining_at_line(LineIndex::new(3));
    let rows_before = before.outlining().display_map().row_count();
    let mut editor = model(text);

    // Act
    editor.collapse_as_in(before.outlining().regions());

    // Assert
    let display = editor.outlining().display_map();
    assert_eq!((rows_before, display.row_count()), (5, 5), "the rows are at once what they were");
    assert_eq!(display.line_of_row(DisplayRow::new(4)), LineIndex::new(6), "the lines of the second block are hidden");
    let snapshot = editor.snapshot();
    editor.set_regions(BraceStructureProvider.regions(&snapshot), snapshot.version());
    assert_eq!(editor.outlining().display_map().row_count(), 5, "the block stays collapsed when the regions of the text are found");
    assert!(editor.toggle_outlining_at_line(LineIndex::new(0)), "and the other regions are there, expanded");
    assert_eq!(editor.outlining().display_map().row_count(), 3);
}

#[test]
fn collapse_as_in_when_the_text_is_another_should_collapse_only_the_regions_that_it_has_at_the_same_places() {
    // Arrange
    let mut before = outlined("a {\n    b;\n}\nc {\n    d;\n}\n");
    before.toggle_all_outlining();
    let cases = [
        ("the second block is gone", "a {\n    b;\n}\nc;;\n    d;\n;\n", 2),
        ("both blocks are gone", "a;;\n    b;\n;\nc;;\n    d;\n;\n", 0),
        ("the text ends before the blocks", "a", 0),
        ("the text is empty", "", 0),
    ];

    for (case, text, hidden_lines) in cases {
        let mut editor = model(text);
        editor.set_selection(caret(5));

        // Act
        editor.collapse_as_in(before.outlining().regions());

        // Assert
        let rows = editor.outlining().display_map().row_count();
        assert_eq!(rows, editor.snapshot().line_count() - hidden_lines, "case: {case}");
        let snapshot = editor.snapshot();
        let head = editor.selection().head;
        assert!(editor.outlining().collapsed_range_containing(head, &snapshot).is_none(), "the caret is not in hidden text, case: {case}");
    }
}

#[test]
fn collapse_as_in_when_the_model_has_regions_should_collapse_those_at_the_same_places_and_expand_the_others() {
    // Arrange
    let text = "a {\n    b;\n}\nc {\n    d;\n}\n";
    let mut before = outlined(text);
    before.toggle_outlining_at_line(LineIndex::new(3));
    let mut editor = outlined(text);
    editor.toggle_outlining_at_line(LineIndex::new(0));

    // Act
    editor.collapse_as_in(before.outlining().regions());

    // Assert
    let display = editor.outlining().display_map();
    let lines: Vec<usize> = (0..display.row_count()).map(|row| display.line_of_row(DisplayRow::new(row)).get()).collect();
    assert_eq!(lines, [0, 1, 2, 3, 6], "only the second block is collapsed");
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

#[test]
fn insert_text_when_there_are_several_carets_should_type_at_each_as_one_undo_step() {
    // Arrange
    let mut editor = with_carets("ab\ncd\nef", &[(1, 1), (4, 4), (6, 8)]);

    // Act
    editor.insert_text("x").expect("the edit applies");
    editor.insert_text("y").expect("the edit applies");
    let typed = text_of(&editor);
    editor.undo().expect("the undo applies");

    // Assert
    assert_eq!(typed, "axyb\ncxyd\nxy", "EDITOR-100");
    assert_eq!(text_of(&editor), "ab\ncd\nef", "EDITOR-100: one undo step");
    assert_eq!(carets_of(&editor), [(1, 1), (4, 4), (6, 8)], "undo brings every caret back");
}

#[test]
fn delete_backward_and_move_caret_when_carets_meet_should_merge_them() {
    // Arrange
    let mut editor = with_carets("abc", &[(1, 1), (2, 2)]);

    // Act
    editor.delete_backward().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "c");
    assert_eq!(carets_of(&editor), [(0, 0)], "EDITOR-100: carets that meet merge");
}

#[test]
fn move_caret_when_there_are_several_carets_should_move_and_extend_each() {
    // Arrange
    let mut editor = with_carets("one two\nthree four", &[(0, 0), (8, 8)]);

    // Act
    editor.move_caret(Movement::WordRight, SelectionMode::Extend);

    // Assert
    assert_eq!(carets_of(&editor), [(0, 4), (8, 14)], "EDITOR-100");
}

#[test]
fn add_selection_when_clicking_new_and_existing_carets_should_add_then_remove_them() {
    // Arrange
    let mut editor = model("abcdef");

    // Act
    editor.add_selection(caret(3));
    let added = carets_of(&editor);
    editor.add_selection(caret(0));
    let removed = carets_of(&editor);
    editor.add_selection(caret(3));

    // Assert
    assert_eq!(added, [(0, 0), (3, 3)], "EDITOR-096");
    assert_eq!(removed, [(3, 3)], "EDITOR-096: a click on a caret removes it");
    assert_eq!(carets_of(&editor), [(3, 3)], "the only caret stays");
}

#[test]
fn set_primary_selection_when_dragged_over_another_caret_should_replace_the_primary_and_merge() {
    // Arrange
    let mut editor = with_carets("abcdefgh", &[(1, 1), (6, 6)]);

    // Act
    editor.set_primary_selection(Selection::new(ByteOffset::new(6), ByteOffset::new(4)));
    let kept = carets_of(&editor);
    editor.set_primary_selection(Selection::new(ByteOffset::new(6), ByteOffset::new(0)));

    // Assert
    assert_eq!(kept, [(1, 1), (6, 4)], "EDITOR-096: the other carets stay");
    assert_eq!(carets_of(&editor), [(6, 0)], "EDITOR-100: a caret it covers merges into it");
}

#[test]
fn clear_selection_when_there_are_several_carets_should_keep_the_primary_then_clear_it() {
    // Arrange
    let mut editor = with_carets("abcdef", &[(0, 1), (3, 5)]);

    // Act
    editor.clear_selection();
    let first = carets_of(&editor);
    editor.clear_selection();

    // Assert
    assert_eq!(first, [(3, 5)], "EDITOR-102: the primary caret stays");
    assert_eq!(carets_of(&editor), [(5, 5)], "EDITOR-102: the second Esc clears its selection");
}

#[test]
fn insert_next_matching_caret_when_pressed_repeatedly_should_select_the_word_then_each_match() {
    // Arrange
    let mut editor = with_carets("cat dog cat cat", &[(1, 1)]);

    // Act
    let word = (editor.insert_next_matching_caret(), carets_of(&editor));
    let second = (editor.insert_next_matching_caret(), carets_of(&editor));
    editor.insert_next_matching_caret();
    let at_end = editor.insert_next_matching_caret();

    // Assert
    assert_eq!(word, (true, vec![(0, 3)]), "EDITOR-097: an empty selection takes the word first");
    assert_eq!(second, (true, vec![(0, 3), (8, 11)]), "EDITOR-097");
    assert_eq!(carets_of(&editor), [(0, 3), (8, 11), (12, 15)]);
    assert!(!at_end, "EDITOR-097: no further occurrence");
}

#[test]
fn skip_next_matching_caret_when_a_match_is_unwanted_should_move_the_newest_selection_on() {
    // Arrange
    let mut editor = with_carets("cat dog cat cat", &[(0, 3)]);
    editor.insert_next_matching_caret();

    // Act
    let skipped = editor.skip_next_matching_caret();

    // Assert
    assert!(skipped);
    assert_eq!(carets_of(&editor), [(0, 3), (12, 15)], "EDITOR-098");
    assert_eq!(editor.selection(), Selection::new(ByteOffset::new(12), ByteOffset::new(15)));
}

#[test]
fn insert_carets_at_all_matching_when_called_should_select_every_occurrence() {
    // Arrange
    let mut editor = with_carets("cat dog cat cat", &[(9, 9)]);

    // Act
    let selected = editor.insert_carets_at_all_matching();

    // Assert
    assert!(selected);
    assert_eq!(carets_of(&editor), [(0, 3), (8, 11), (12, 15)], "EDITOR-099");
    assert_eq!(editor.selection(), Selection::new(ByteOffset::new(8), ByteOffset::new(11)), "the primary caret stays primary");
    assert!(!model("").insert_carets_at_all_matching(), "an empty text has nothing to match");
}

/// A search can be limited to a rectangle (QUICKFIND-034): what counts are its lines that reach its columns.
#[test]
fn selected_rectangle_when_the_selection_is_one_should_return_its_lines() {
    // Arrange
    let mut editor = model("abc\n\nabcdef\n");
    let before = editor.selected_rectangle();

    // Act
    for movement in [Movement::Down, Movement::Down, Movement::Right, Movement::Right] {
        editor.extend_column_selection(movement);
    }

    // Assert
    let places =
        |selected: Option<Vec<Range<ByteOffset>>>| selected.map(|all| all.iter().map(|range| (range.start.get(), range.end.get())).collect::<Vec<_>>());
    assert_eq!((places(before), places(editor.selected_rectangle())), (None, Some(vec![(0, 2), (5, 7)])));
    editor.select_all();
    assert_eq!(editor.selected_rectangle(), None);
}

#[test]
fn extend_column_selection_when_moving_down_and_right_should_put_a_caret_on_each_line() {
    // Arrange
    let mut editor = with_carets("abcd\nef\nghij\n", &[(1, 1)]);

    // Act
    editor.extend_column_selection(Movement::Down);
    editor.extend_column_selection(Movement::Down);
    editor.extend_column_selection(Movement::Right);
    editor.extend_column_selection(Movement::Right);
    let rectangle = carets_of(&editor);
    editor.insert_text("X").expect("the edit applies");

    // Assert
    assert_eq!(rectangle, [(1, 3), (6, 7), (9, 11)], "EDITOR-103: a short line gets its caret at its end");
    assert_eq!(text_of(&editor), "aXd\neX\ngXj\n", "EDITOR-103: typing replaces each line's part");
}

#[test]
fn extend_column_selection_when_a_line_is_shorter_should_keep_the_column_past_its_end() {
    // Arrange
    let mut editor = with_carets("abcdef\nab\nabcdef", &[(4, 4)]);

    // Act
    editor.extend_column_selection(Movement::Down);
    editor.extend_column_selection(Movement::Down);
    let (carets, columns) = (carets_of(&editor), virtual_heads_of(&editor));
    editor.insert_text("X").expect("the edit applies");
    let typed = text_of(&editor);
    editor.undo().expect("the undo applies");

    // Assert
    assert_eq!(carets, [(4, 4), (9, 9), (14, 14)], "EDITOR-103: the short line's caret stands at its end in the text");
    assert_eq!(columns, [0, 2, 0], "EDITOR-116: two columns past the short line's end");
    assert_eq!(typed, "abcdXef\nab  X\nabcdXef", "EDITOR-116: typing pads the short line up to the column");
    assert_eq!(text_of(&editor), "abcdef\nab\nabcdef", "EDITOR-116: padding and typing undo as one step");
    assert_eq!(virtual_heads_of(&editor), [0, 2, 0], "undo brings the carets back past the line's end");
}

#[test]
fn delete_backward_and_forward_when_a_caret_is_past_its_line_end_should_move_it_without_editing() {
    // Arrange
    let mut backward = with_carets("abcdef\nab\nabcdef", &[(4, 4)]);
    let mut forward = with_carets("abcdef\nab\nabcdef", &[(4, 4)]);
    for editor in [&mut backward, &mut forward] {
        editor.extend_column_selection(Movement::Down);
        editor.extend_column_selection(Movement::Down);
    }

    // Act
    backward.delete_backward().expect("the edit applies");
    let after_backspace = (text_of(&backward), virtual_heads_of(&backward));
    backward.move_caret(Movement::Right, SelectionMode::Move);
    let after_right = virtual_heads_of(&backward);
    backward.insert_text("X").expect("the edit applies");
    forward.delete_forward().expect("the edit applies");

    // Assert
    assert_eq!(after_backspace, ("abcef\nab\nabcef".to_owned(), vec![0, 1, 0]), "EDITOR-116: Backspace steps the caret a column left");
    assert_eq!(after_right, [0, 2, 0], "EDITOR-116: Right moves every caret a column, past the line's end too");
    assert_eq!(text_of(&backward), "abceXf\nab  X\nabceXf");
    assert_eq!(text_of(&forward), "abcdf\nab\nabcdf", "EDITOR-116: Delete leaves the short line alone");
    assert_eq!(virtual_heads_of(&forward), [0, 2, 0]);
}

#[test]
fn select_column_rectangle_when_a_line_ends_before_it_should_type_at_its_left_column() {
    // Arrange
    let mut editor = model("abcdef\na\nabcdef");
    editor.select_column_rectangle((LineIndex::new(0), 3), (LineIndex::new(2), 5));
    let spaces: Vec<VirtualSpace> = editor.selections().virtual_spaces().collect();

    // Act
    editor.insert_text("Z").expect("the edit applies");

    // Assert
    assert_eq!(spaces.get(1), Some(&VirtualSpace { anchor: 2, head: 4 }), "EDITOR-104: the rectangle reaches past the short line's end");
    assert_eq!(text_of(&editor), "abcZf\na  Z\nabcZf", "EDITOR-116: typing over the rectangle pads to its left column");
    assert_eq!(virtual_heads_of(&editor), [0, 0, 0]);
}

#[test]
fn clear_selection_and_caret_character_column_when_a_caret_is_past_its_line_end_should_count_and_then_snap_back() {
    // Arrange
    let mut editor = model("abcdef\nab\nabcdef");
    editor.select_column_rectangle((LineIndex::new(0), 4), (LineIndex::new(1), 4));

    // Act
    let column = editor.caret_character_column();
    editor.clear_selection();

    // Assert
    assert_eq!(column, 4, "EDITOR-116: the bottom bar counts the columns past the line's end");
    assert_eq!(carets_of(&editor), [(9, 9)], "EDITOR-102: the primary caret stays");
    assert_eq!(virtual_heads_of(&editor), [0], "EDITOR-116: a lone caret snaps back to its line's end");
    assert_eq!(editor.caret_character_column(), 2);
}

#[test]
fn extend_column_selection_when_reaching_line_ends_and_words_should_follow_each_line() {
    // Arrange
    let mut editor = with_carets("ab cd\nx\n", &[(0, 0)]);

    // Act
    editor.extend_column_selection(Movement::Down);
    editor.extend_column_selection(Movement::LineEnd);
    let ends = carets_of(&editor);
    editor.extend_column_selection(Movement::LineStart);
    editor.extend_column_selection(Movement::WordRight);
    editor.extend_column_selection(Movement::WordLeft);
    editor.extend_column_selection(Movement::Left);
    editor.extend_column_selection(Movement::Up);

    // Assert
    assert_eq!(ends, [(0, 5), (6, 7)], "EDITOR-103: End reaches each line's end");
    assert_eq!(carets_of(&editor), [(0, 0)]);
}

#[test]
fn select_column_rectangle_when_dragged_should_select_the_rectangle() {
    // Arrange
    let mut editor = model("abcd\nefgh\n");

    // Act
    editor.select_column_rectangle((LineIndex::new(1), 3), (LineIndex::new(0), 1));

    // Assert
    assert_eq!(carets_of(&editor), [(3, 1), (8, 6)], "EDITOR-104");
    assert_eq!(editor.selection(), Selection::new(ByteOffset::new(3), ByteOffset::new(1)), "the head's line is primary");
}

#[test]
fn copy_and_paste_when_there_are_several_selections_should_go_one_line_per_caret() {
    // Arrange
    let mut editor = with_carets("a1 b2 c3", &[(0, 2), (3, 5), (6, 8)]);

    // Act
    let copied = editor.copy();
    editor.move_caret(Movement::Right, SelectionMode::Move);
    editor.paste(&copied).expect("the edit applies");
    let distributed = text_of(&editor);
    let mut single = model("x");
    single.paste(&copied).expect("the edit applies");

    // Assert
    assert_eq!(copied, CopiedText { text: "a1\nb2\nc3".to_owned(), is_whole_line: false }, "EDITOR-101");
    assert_eq!(distributed, "a1a1 b2b2 c3c3", "EDITOR-101: one line per caret");
    assert_eq!(text_of(&single), "a1\nb2\nc3x");
}

#[test]
fn cut_when_several_carets_have_no_selection_should_cut_their_lines() {
    // Arrange
    let mut editor = with_carets("one\ntwo\nthree\n", &[(1, 1), (9, 9)]);

    // Act
    let cut = editor.cut().expect("the edit applies");

    // Assert
    assert_eq!(cut, CopiedText { text: "one\nthree\n".to_owned(), is_whole_line: true });
    assert_eq!(text_of(&editor), "two\n");
}

#[test]
fn move_lines_up_and_down_when_called_should_move_the_lines_and_the_caret_with_them() {
    // Arrange
    let mut editor = with_carets("one\ntwo\nthree", &[(5, 5)]);

    // Act
    let up = editor.move_lines_up().expect("the edit applies");
    let after_up = (text_of(&editor), carets_of(&editor));
    let at_top = editor.move_lines_up().expect("the edit applies");
    editor.move_lines_down().expect("the edit applies");
    editor.move_lines_down().expect("the edit applies");
    let at_bottom = editor.move_lines_down().expect("the edit applies");

    // Assert
    assert!(up && !at_top && !at_bottom, "EDITOR-105: nothing moves past the first or last line");
    assert_eq!(after_up, ("two\none\nthree".to_owned(), vec![(1, 1)]), "EDITOR-105");
    assert_eq!(text_of(&editor), "one\nthree\ntwo");
    assert_eq!(carets_of(&editor), [(11, 11)], "the caret moves with its line");
}

#[test]
fn move_lines_down_when_whole_lines_are_selected_should_keep_them_selected() {
    // Arrange
    let mut editor = with_carets("a\nb\nc\n", &[(0, 4)]);

    // Act
    editor.move_lines_down().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "c\na\nb\n", "EDITOR-105");
    assert_eq!(carets_of(&editor), [(2, 6)]);
}

#[test]
fn move_lines_up_when_a_collapsed_region_is_above_should_pass_it_as_one_line() {
    // Arrange
    let mut editor = outlined("a {\n    b;\n}\nc\n");
    editor.toggle_outlining_at_line(LineIndex::new(0));
    editor.set_selection(caret(13));

    // Act
    editor.move_lines_up().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "c\na {\n    b;\n}\n", "EDITOR-105");
    assert_eq!(carets_of(&editor), [(0, 0)]);
}

#[test]
fn transpose_lines_when_called_should_swap_the_caret_line_with_the_next() {
    // Arrange
    let mut editor = with_carets("one\ntwo\n", &[(1, 1)]);

    // Act
    let swapped = editor.transpose_lines().expect("the edit applies");

    // Assert
    assert!(swapped);
    assert_eq!(text_of(&editor), "two\none\n", "EDITOR-111");
    assert_eq!(carets_of(&editor), [(5, 5)]);
}

#[test]
fn duplicate_when_called_should_copy_the_line_or_the_selection_after_itself() {
    // Arrange
    let mut line = with_carets("ab\ncd", &[(1, 1)]);
    let mut selected = with_carets("ab cd", &[(0, 2)]);

    // Act
    line.duplicate().expect("the edit applies");
    selected.duplicate().expect("the edit applies");

    // Assert
    assert_eq!((text_of(&line), carets_of(&line)), ("ab\nab\ncd".to_owned(), vec![(4, 4)]), "EDITOR-106");
    assert_eq!((text_of(&selected), carets_of(&selected)), ("abab cd".to_owned(), vec![(2, 4)]), "EDITOR-106");
}

#[test]
fn open_line_above_and_below_when_called_should_add_an_indented_line_and_go_there() {
    // Arrange
    let mut above = with_carets("  ab\ncd", &[(3, 3)]);
    let mut below = with_carets("  ab\ncd", &[(3, 3)]);

    // Act
    above.open_line_above().expect("the edit applies");
    below.open_line_below().expect("the edit applies");

    // Assert
    assert_eq!((text_of(&above), carets_of(&above)), ("  \n  ab\ncd".to_owned(), vec![(2, 2)]), "EDITOR-107");
    assert_eq!((text_of(&below), carets_of(&below)), ("  ab\n  \ncd".to_owned(), vec![(7, 7)]), "EDITOR-107");
}

#[test]
fn change_case_when_text_is_selected_should_change_it_and_keep_it_selected() {
    // Arrange
    let mut editor = with_carets("Hello World", &[(11, 6)]);
    let mut empty = model("abc");

    // Act
    let changed = editor.change_case(LetterCase::Upper).expect("the edit applies");
    let nothing = empty.change_case(LetterCase::Lower).expect("nothing to change applies");
    editor.change_case(LetterCase::Lower).expect("the edit applies");

    // Assert
    assert!(changed && !nothing, "EDITOR-109");
    assert_eq!(text_of(&editor), "Hello world");
    assert_eq!(carets_of(&editor), [(11, 6)], "the selection stays, in its direction");
}

#[test]
fn comment_lines_when_toggled_should_comment_at_the_smallest_indentation_then_uncomment() {
    // Arrange
    let mut editor = with_carets("    a;\n\n  b;\n", &[(0, 11)]);

    // Act
    let commented = editor.comment_lines("//", CommentAction::Toggle).expect("the edit applies");
    let after_comment = text_of(&editor);
    editor.comment_lines("//", CommentAction::Toggle).expect("the edit applies");
    let after_uncomment = text_of(&editor);
    let nothing = editor.comment_lines("//", CommentAction::Uncomment).expect("the edit applies");
    editor.comment_lines("//", CommentAction::Comment).expect("the edit applies");

    // Assert
    assert!(commented && !nothing, "EDITOR-110");
    assert_eq!(after_comment, "  //  a;\n\n  //b;\n", "EDITOR-110: at the smallest indentation, blank lines left alone");
    assert_eq!(after_uncomment, "    a;\n\n  b;\n");
    assert_eq!(text_of(&editor), "  //  a;\n\n  //b;\n");
}

#[test]
fn transpose_words_when_the_caret_is_in_a_word_should_swap_it_with_the_next() {
    // Arrange
    let mut editor = with_carets("one, two three", &[(1, 1)]);
    let mut last = with_carets("one", &[(3, 3)]);

    // Act
    let swapped = editor.transpose_words().expect("the edit applies");
    let nothing = last.transpose_words().expect("nothing to swap applies");

    // Assert
    assert!(swapped && !nothing);
    assert_eq!(text_of(&editor), "two, one three", "EDITOR-111");
    assert_eq!(carets_of(&editor), [(8, 8)]);
}

#[test]
fn swap_anchor_when_called_should_move_each_caret_to_the_other_end() {
    // Arrange
    let mut editor = with_carets("abcdef", &[(0, 2), (3, 5)]);

    // Act
    editor.swap_anchor();

    // Assert
    assert_eq!(carets_of(&editor), [(2, 0), (5, 3)], "EDITOR-112");
}

#[test]
fn go_to_brace_when_beside_a_bracket_should_move_or_extend_to_its_match() {
    // Arrange
    let mut editor = with_carets("f(a, (b))", &[(1, 1)]);
    let mut nowhere = with_carets("ab", &[(1, 1)]);

    // Act
    let moved = editor.go_to_brace(SelectionMode::Move);
    let at_match = carets_of(&editor);
    editor.go_to_brace(SelectionMode::Extend);

    // Assert
    assert!(moved && !nowhere.go_to_brace(SelectionMode::Move), "EDITOR-113");
    assert_eq!(at_match, [(9, 9)]);
    assert_eq!(carets_of(&editor), [(9, 1)], "EDITOR-113: the extending form selects up to the match");
}

#[test]
fn delete_horizontal_white_space_when_called_should_remove_spaces_around_carets_and_in_selections() {
    // Arrange
    let mut editor = with_carets("a  \t b\nc d e", &[(2, 2), (8, 13)]);

    // Act
    editor.delete_horizontal_white_space().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "ab\ncde", "EDITOR-114");
}

#[test]
fn expand_and_contract_selection_when_repeated_should_grow_through_units_and_back() {
    // Arrange
    let mut editor = outlined("fn a() {\n    let value = 1;\n}\n");
    editor.set_selection(caret(18));

    // Act
    let word = (editor.expand_selection(), carets_of(&editor));
    let line = (editor.expand_selection(), carets_of(&editor));
    let block = (editor.expand_selection(), carets_of(&editor));
    let contracted = (editor.contract_selection(), carets_of(&editor));
    editor.contract_selection();
    editor.contract_selection();
    let nothing_left = editor.contract_selection();

    // Assert
    assert_eq!(word, (true, vec![(17, 22)]), "EDITOR-108: the word first");
    assert_eq!(line, (true, vec![(13, 27)]), "EDITOR-108: then the line's text");
    assert_eq!(block, (true, vec![(0, 29)]), "EDITOR-108: then the region");
    assert_eq!(contracted, (true, vec![(13, 27)]), "EDITOR-108: contract steps back");
    assert!(!nothing_left);
    assert_eq!(carets_of(&editor), [(18, 18)]);
}

#[test]
fn can_contract_selection_when_the_selection_was_expanded_should_be_true_until_it_is_back() {
    // Arrange
    let mut editor = outlined("fn a() {\n    let value = 1;\n}\n");
    editor.set_selection(caret(18));
    let before = editor.can_contract_selection();
    editor.expand_selection();

    // Act
    let expanded = editor.can_contract_selection();

    // Assert
    editor.contract_selection();
    assert_eq!((before, expanded, editor.can_contract_selection()), (false, true, false), "EDITOR-108");
}

#[test]
fn expand_to_containing_block_when_inside_braces_should_select_the_block() {
    // Arrange
    let mut editor = outlined("fn a() {\n    b;\n}\n");
    editor.set_selection(caret(14));
    let mut outside = outlined("x\n");

    // Act
    let expanded = editor.expand_to_containing_block();

    // Assert
    assert!(expanded && !outside.expand_to_containing_block(), "EDITOR-108");
    assert_eq!(carets_of(&editor), [(7, 17)]);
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

    /// Covers UNDOREDO-035 and UNDOREDO-036.
    #[test]
    fn undo_steps_and_redo_steps_when_taken_at_once_should_leave_what_one_by_one_leaves(
        text in "[a-c {}\n]{0,30}",
        actions in session_actions(),
        undone_thousandths in 0_usize..=1000,
        redone_thousandths in 0_usize..=1000,
    ) {
        // Arrange
        let mut at_once = edited(&text, &actions).expect("every action applies");
        let mut one_by_one = edited(&text, &actions).expect("every action applies");
        let undone = at_once.undo_step_count() * undone_thousandths / 1000;

        // Act
        let did_undo = at_once.undo_steps(undone).expect("undo applies");
        for _ in 0..undone {
            one_by_one.undo().expect("undo applies");
        }
        let after_undo = (whole_state_of(&at_once), whole_state_of(&one_by_one));
        let redone = at_once.redo_step_count() * redone_thousandths / 1000;
        let did_redo = at_once.redo_steps(redone).expect("redo applies");
        for _ in 0..redone {
            one_by_one.redo().expect("redo applies");
        }
        let after_redo = (whole_state_of(&at_once), whole_state_of(&one_by_one));
        for editor in [&mut at_once, &mut one_by_one] {
            editor.insert_text("z").expect("the edit applies");
        }

        // Assert
        prop_assert_eq!((did_undo, did_redo), (undone > 0, redone > 0));
        prop_assert_eq!(after_undo.0, after_undo.1);
        prop_assert_eq!(after_redo.0, after_redo.1);
        prop_assert_eq!(whole_state_of(&at_once), whole_state_of(&one_by_one), "a new edit after it does the same too");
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

/// The classification the classification tests give keywords.
const KEYWORD: Classification = Classification::new("keyword");

/// Returns the classified spans of each line of the model's text, as (start, end, classification name) counted from the
/// line's start.
fn classified_lines_of(model: &EditorModel) -> Vec<Vec<(usize, usize, &'static str)>> {
    let snapshot = model.snapshot();
    (0..snapshot.line_count())
        .map(|line| {
            let spans = model.classifications().spans_on_line(LineIndex::new(line));
            spans.iter().map(|span| (span.range.start.get(), span.range.end.get(), span.classification.name())).collect()
        })
        .collect()
}

#[test]
fn apply_classification_update_when_the_update_is_for_the_current_version_should_take_it_as_it_is() {
    // Arrange
    let mut editor = model("int a;\nint b;");
    let update = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [0, 7].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 3), classification: KEYWORD }).to_vec(),
    };

    // Act
    editor.apply_classification_update(update, editor.version());

    // Assert
    assert_eq!(classified_lines_of(&editor), [vec![(0, 3, "keyword")], vec![(0, 3, "keyword")]]);
}

#[test]
fn apply_classification_update_when_lines_were_inserted_since_should_move_the_spans_with_their_text() {
    // Arrange
    let mut editor = model("int a;\nint b;");
    let classified_version = editor.version();
    let update = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [0, 7].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 3), classification: KEYWORD }).to_vec(),
    };
    editor.insert_text("// new\n").expect("the edit applies");

    // Act
    editor.apply_classification_update(update, classified_version);

    // Assert
    assert_eq!(text_of(&editor), "// new\nint a;\nint b;");
    assert_eq!(classified_lines_of(&editor), [vec![], vec![(0, 3, "keyword")], vec![(0, 3, "keyword")]]);
}

#[test]
fn apply_classification_update_when_text_was_typed_on_a_line_since_should_keep_the_spans_on_their_text() {
    // Arrange
    let mut editor = model("int a; int b;");
    let classified_version = editor.version();
    let update = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [0, 7].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 3), classification: KEYWORD }).to_vec(),
    };
    editor.set_selection(caret(4));
    editor.insert_text("x").expect("the edit applies");
    editor.insert_text("y").expect("the edit applies");

    // Act
    editor.apply_classification_update(update, classified_version);

    // Assert
    assert_eq!(text_of(&editor), "int xya; int b;");
    assert_eq!(classified_lines_of(&editor), [vec![(0, 3, "keyword"), (9, 12, "keyword")]]);
}

#[test]
fn insert_newline_when_the_text_is_classified_should_move_the_classifications_with_their_lines() {
    // Arrange
    let mut editor = model("int a;\nint b;");
    let update = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [0, 7].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 3), classification: KEYWORD }).to_vec(),
    };
    editor.apply_classification_update(update, editor.version());

    // Act
    editor.insert_newline().expect("the edit applies");

    // Assert
    assert_eq!(classified_lines_of(&editor), [vec![], vec![(0, 3, "keyword")], vec![(0, 3, "keyword")]]);
}

#[test]
fn delete_backward_when_the_text_is_classified_should_move_the_classifications_with_their_text() {
    // Arrange
    let mut editor = model("int a;\nint b;");
    let update = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [0, 7].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 3), classification: KEYWORD }).to_vec(),
    };
    editor.apply_classification_update(update, editor.version());
    editor.set_selection(caret(7));

    // Act
    editor.delete_backward().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "int a;int b;");
    assert_eq!(classified_lines_of(&editor), [vec![(0, 3, "keyword"), (6, 9, "keyword")]]);
}

#[test]
fn undo_when_the_text_is_classified_should_move_the_classifications_back_with_the_text() {
    // Arrange
    let mut editor = model("int a;\nint b;");
    let update = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [0, 7].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 3), classification: KEYWORD }).to_vec(),
    };
    editor.apply_classification_update(update, editor.version());
    editor.insert_text("// new\n").expect("the edit applies");

    // Act
    editor.undo().expect("the undo applies");

    // Assert
    assert_eq!(text_of(&editor), "int a;\nint b;");
    assert_eq!(classified_lines_of(&editor), [vec![(0, 3, "keyword")], vec![(0, 3, "keyword")]]);
}

/// The classification the semantic tests' syntax pass gives names.
const NAME: Classification = Classification::new("variable");

/// The classification the semantic tests' semantic pass gives local names.
const LOCAL: Classification = Classification::new("variable.local");

/// The classification the semantic tests' syntax pass gives strings.
const STRING: Classification = Classification::new("string");

/// The classification the semantic tests' semantic pass gives string escapes.
const STRING_ESCAPE: Classification = Classification::new("string.escape");

/// Returns the semantic pass's spans of each line of the model's text, as (start, end, classification name) counted
/// from the line's start.
fn semantic_lines_of(model: &EditorModel) -> Vec<Vec<(usize, usize, &'static str)>> {
    let snapshot = model.snapshot();
    (0..snapshot.line_count())
        .map(|line| {
            let spans = model.semantic_classifications().spans_on_line(LineIndex::new(line));
            spans.iter().map(|span| (span.range.start.get(), span.range.end.get(), span.classification.name())).collect()
        })
        .collect()
}

/// Returns the spans each line of the model's text is colored by, as (start, end, classification name) counted from the
/// line's start.
fn colored_lines_of(model: &EditorModel) -> Vec<Vec<(usize, usize, &'static str)>> {
    let snapshot = model.snapshot();
    (0..snapshot.line_count())
        .map(|line| {
            let spans = model.colored_spans_on_line(LineIndex::new(line));
            spans.iter().map(|span| (span.range.start.get(), span.range.end.get(), span.classification.name())).collect()
        })
        .collect()
}

/// Covers SYNTAX-003 and SYNTAX-006.
#[test]
fn colored_spans_on_line_when_a_semantic_span_covers_a_syntax_span_should_return_the_semantic_span_and_the_other_syntax_spans() {
    // Arrange
    let mut editor = model("int total = count;");
    let syntax = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: vec![
            ClassifiedSpan { range: ByteOffset::new(0)..ByteOffset::new(3), classification: KEYWORD },
            ClassifiedSpan { range: ByteOffset::new(4)..ByteOffset::new(9), classification: NAME },
            ClassifiedSpan { range: ByteOffset::new(12)..ByteOffset::new(17), classification: NAME },
        ],
    };
    editor.apply_classification_update(syntax, editor.version());
    let semantic = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: vec![ClassifiedSpan { range: ByteOffset::new(4)..ByteOffset::new(9), classification: LOCAL }],
    };
    editor.apply_semantic_update(semantic, editor.version());

    // Act
    let spans = editor.colored_spans_on_line(LineIndex::new(0));

    // Assert
    let colored: Vec<(usize, usize, &str)> = spans.iter().map(|span| (span.range.start.get(), span.range.end.get(), span.classification.name())).collect();
    assert_eq!(
        colored,
        [(0, 3, "keyword"), (4, 9, "variable.local"), (12, 17, "variable")],
        "a name the semantic pass leaves alone keeps the syntax pass's color"
    );
}

/// Covers SYNTAX-003.
#[test]
fn colored_spans_on_line_when_semantic_spans_partly_cover_syntax_spans_should_return_the_uncovered_parts_of_the_syntax_spans() {
    // Arrange
    let cases = [
        ("inside a syntax span", 4..6, vec![(2, 4, "string"), (4, 6, "string.escape"), (6, 10, "string"), (12, 16, "keyword")]),
        ("over the start of a syntax span", 0..4, vec![(0, 4, "string.escape"), (4, 10, "string"), (12, 16, "keyword")]),
        ("over the end of a syntax span", 8..11, vec![(2, 8, "string"), (8, 11, "string.escape"), (12, 16, "keyword")]),
        ("across two syntax spans", 8..14, vec![(2, 8, "string"), (8, 14, "string.escape"), (14, 16, "keyword")]),
        ("exactly over a syntax span", 12..16, vec![(2, 10, "string"), (12, 16, "string.escape")]),
        ("over every syntax span", 0..20, vec![(0, 20, "string.escape")]),
    ];
    let prepared = cases.map(|(case, semantic_range, expected)| {
        let mut editor = model("0123456789abcdefghij");
        let syntax = ClassificationUpdate {
            range: ByteOffset::new(0)..editor.snapshot().length(),
            spans: vec![
                ClassifiedSpan { range: ByteOffset::new(2)..ByteOffset::new(10), classification: STRING },
                ClassifiedSpan { range: ByteOffset::new(12)..ByteOffset::new(16), classification: KEYWORD },
            ],
        };
        editor.apply_classification_update(syntax, editor.version());
        let semantic = ClassificationUpdate {
            range: ByteOffset::new(0)..editor.snapshot().length(),
            spans: vec![ClassifiedSpan { range: ByteOffset::new(semantic_range.start)..ByteOffset::new(semantic_range.end), classification: STRING_ESCAPE }],
        };
        editor.apply_semantic_update(semantic, editor.version());
        (case, editor, expected)
    });

    for (case, editor, expected) in prepared {
        // Act
        let spans = editor.colored_spans_on_line(LineIndex::new(0));

        // Assert
        let colored: Vec<(usize, usize, &str)> = spans.iter().map(|span| (span.range.start.get(), span.range.end.get(), span.classification.name())).collect();
        assert_eq!(colored, expected, "case: {case}");
    }
}

/// Covers SYNTAX-003.
#[test]
fn colored_spans_on_line_when_no_semantic_update_came_should_return_the_syntax_spans() {
    // Arrange
    let mut editor = model("int a;\nint b;");
    let syntax = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [0, 7].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 3), classification: KEYWORD }).to_vec(),
    };
    editor.apply_classification_update(syntax, editor.version());

    // Act
    let colored = colored_lines_of(&editor);

    // Assert
    assert_eq!(colored, classified_lines_of(&editor));
}

#[test]
fn apply_semantic_update_when_the_update_is_for_the_current_version_should_keep_its_spans_apart_from_the_syntax_spans() {
    // Arrange
    let mut editor = model("int a;\nint b;");
    let syntax = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [0, 7].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 3), classification: KEYWORD }).to_vec(),
    };
    editor.apply_classification_update(syntax, editor.version());
    let semantic = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [4, 11].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 1), classification: LOCAL }).to_vec(),
    };

    // Act
    editor.apply_semantic_update(semantic, editor.version());

    // Assert
    assert_eq!(semantic_lines_of(&editor), [vec![(4, 5, "variable.local")], vec![(4, 5, "variable.local")]]);
    assert_eq!(classified_lines_of(&editor), [vec![(0, 3, "keyword")], vec![(0, 3, "keyword")]], "the syntax pass's spans are kept as they were");
}

#[test]
fn apply_semantic_update_when_text_was_typed_on_an_earlier_line_since_should_move_the_later_lines_spans_with_their_text() {
    // Arrange
    let mut editor = model("int a;\nint b;");
    let classified_version = editor.version();
    let semantic = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [4, 11].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 1), classification: LOCAL }).to_vec(),
    };
    editor.set_selection(caret(0));
    editor.insert_text("x").expect("the edit applies");
    editor.insert_text("y").expect("the edit applies");

    // Act
    editor.apply_semantic_update(semantic, classified_version);

    // Assert
    assert_eq!(text_of(&editor), "xyint a;\nint b;");
    assert_eq!(semantic_lines_of(&editor).get(1), Some(&vec![(4, 5, "variable.local")]), "the span stays on the `b` it was worked out for");
}

#[test]
fn apply_semantic_update_when_lines_were_inserted_since_should_move_the_spans_to_their_new_lines() {
    // Arrange
    let mut editor = model("int a;\nint b;");
    let classified_version = editor.version();
    let semantic = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [4, 11].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 1), classification: LOCAL }).to_vec(),
    };
    editor.set_selection(caret(6));
    editor.insert_newline().expect("the edit applies");

    // Act
    editor.apply_semantic_update(semantic, classified_version);

    // Assert
    assert_eq!(text_of(&editor), "int a;\n\nint b;");
    assert_eq!(semantic_lines_of(&editor).get(2), Some(&vec![(4, 5, "variable.local")]), "the span moved down a line with its text");
}

#[test]
fn apply_semantic_update_when_the_version_is_newer_than_the_text_should_keep_the_semantic_spans_it_had() {
    // Arrange
    let mut editor = model("int a;\nint b;");
    let semantic = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [4, 11].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 1), classification: LOCAL }).to_vec(),
    };
    editor.apply_semantic_update(semantic, editor.version());
    let unknown_version = TextVersion::new(editor.version().get() + 5);
    let unknown = ClassificationUpdate { range: ByteOffset::new(0)..editor.snapshot().length(), spans: Vec::new() };

    // Act
    editor.apply_semantic_update(unknown, unknown_version);

    // Assert
    assert_eq!(semantic_lines_of(&editor), [vec![(4, 5, "variable.local")], vec![(4, 5, "variable.local")]]);
}

#[test]
fn apply_semantic_update_when_the_update_has_no_spans_should_clear_its_range_so_the_syntax_spans_show() {
    // Arrange
    let mut editor = model("int a;\nint b;");
    let syntax = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: vec![
            ClassifiedSpan { range: ByteOffset::new(0)..ByteOffset::new(3), classification: KEYWORD },
            ClassifiedSpan { range: ByteOffset::new(4)..ByteOffset::new(5), classification: NAME },
            ClassifiedSpan { range: ByteOffset::new(7)..ByteOffset::new(10), classification: KEYWORD },
            ClassifiedSpan { range: ByteOffset::new(11)..ByteOffset::new(12), classification: NAME },
        ],
    };
    editor.apply_classification_update(syntax, editor.version());
    let semantic = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [4, 11].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 1), classification: LOCAL }).to_vec(),
    };
    editor.apply_semantic_update(semantic, editor.version());
    let empty = ClassificationUpdate { range: ByteOffset::new(0)..ByteOffset::new(6), spans: Vec::new() };

    // Act
    editor.apply_semantic_update(empty, editor.version());

    // Assert
    assert_eq!(semantic_lines_of(&editor), [vec![], vec![(4, 5, "variable.local")]]);
    assert_eq!(colored_lines_of(&editor), [vec![(0, 3, "keyword"), (4, 5, "variable")], vec![(0, 3, "keyword"), (4, 5, "variable.local")]]);
}

#[test]
fn apply_semantic_update_when_the_range_is_empty_should_change_nothing() {
    // Arrange
    let text = "int a;\nint b;";
    let cases = [("at the start", 0), ("inside a line", 3), ("at the end of the text", text.len())];
    let prepared = cases.map(|(case, offset)| {
        let mut editor = model(text);
        let semantic = ClassificationUpdate {
            range: ByteOffset::new(0)..editor.snapshot().length(),
            spans: [4, 11].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 1), classification: LOCAL }).to_vec(),
        };
        editor.apply_semantic_update(semantic, editor.version());
        (case, editor, ClassificationUpdate { range: ByteOffset::new(offset)..ByteOffset::new(offset), spans: Vec::new() })
    });

    for (case, mut editor, empty) in prepared {
        // Act
        editor.apply_semantic_update(empty, editor.version());

        // Assert
        assert_eq!(semantic_lines_of(&editor), [vec![(4, 5, "variable.local")], vec![(4, 5, "variable.local")]], "case: {case}");
    }
}

#[test]
fn apply_semantic_update_when_a_span_ends_at_the_end_of_the_text_should_keep_it_to_the_last_byte() {
    // Arrange
    let mut editor = model("int a;\nint total");
    let semantic = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: vec![ClassifiedSpan { range: ByteOffset::new(11)..ByteOffset::new(16), classification: LOCAL }],
    };

    // Act
    editor.apply_semantic_update(semantic, editor.version());

    // Assert
    assert_eq!(semantic_lines_of(&editor), [vec![], vec![(4, 9, "variable.local")]]);
}

#[test]
fn apply_semantic_update_when_a_span_runs_over_a_line_break_should_split_it_per_line_before_the_break() {
    // Arrange
    let mut editor = model("s = @\"a\nb\";");
    let verbatim = Classification::new("string.verbatim");
    let semantic = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: vec![ClassifiedSpan { range: ByteOffset::new(4)..ByteOffset::new(10), classification: verbatim }],
    };

    // Act
    editor.apply_semantic_update(semantic, editor.version());

    // Assert
    assert_eq!(semantic_lines_of(&editor), [vec![(4, 7, "string.verbatim")], vec![(0, 2, "string.verbatim")]]);
    assert_eq!(colored_lines_of(&editor), [vec![(4, 7, "string.verbatim")], vec![(0, 2, "string.verbatim")]]);
}

/// Returns an update about the whole text of `editor` that gives every occurrence of each of `words` its classification.
fn update_of_words(editor: &EditorModel, words: &[(&str, Classification)]) -> ClassificationUpdate {
    let text = text_of(editor);
    let mut spans = Vec::new();
    for (word, classification) in words {
        spans.extend(
            text.match_indices(word)
                .map(|(start, found)| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + found.len()), classification: *classification }),
        );
    }
    spans.sort_by_key(|span| span.range.start);
    ClassificationUpdate { range: ByteOffset::new(0)..editor.snapshot().length(), spans }
}

/// Returns a model of `text` in which the syntax pass gave the words `syntax` their classifications and the semantic pass the words `semantic`.
fn colored_model(text: &str, syntax: &[(&str, Classification)], semantic: &[(&str, Classification)]) -> EditorModel {
    let mut editor = model(text);
    editor.apply_classification_update(update_of_words(&editor, syntax), editor.version());
    editor.apply_semantic_update(update_of_words(&editor, semantic), editor.version());
    editor
}

/// Returns what somebody sees of the colors of each line: its colored pieces between the spaces, each as `text:classification`. How the pieces are kept as
/// spans makes no difference, nor does the color of a space, which cannot be seen.
fn colored_words_of(model: &EditorModel) -> Vec<String> {
    let colored_words = |(line, text): (usize, &str)| {
        let spans = model.colored_spans_on_line(LineIndex::new(line));
        let mut words: Vec<(String, &str)> = Vec::new();
        let mut last_end = 0;
        for (start, character) in text.char_indices().filter(|(_, character)| !character.is_whitespace()) {
            let Some(span) = spans.iter().find(|span| span.range.contains(&ByteOffset::new(start))) else { continue };
            let name = span.classification.name();
            match words.last_mut() {
                Some((word, last_name)) if last_end == start && *last_name == name => word.push(character),
                Some(_) | None => words.push((character.to_string(), name)),
            }
            last_end = start + character.len_utf8();
        }
        words.iter().map(|(word, name)| format!("{word}:{name}")).collect::<Vec<_>>().join(" ")
    };
    text_of(model).split('\n').enumerate().map(colored_words).collect()
}

/// Covers SYNTAX-004.
#[test]
fn insert_text_when_a_letter_is_typed_into_a_name_should_keep_the_color_of_the_whole_name_and_of_the_others() {
    // Arrange
    let cases = [("in the middle", 7, "couqnt"), ("at the start", 4, "qcount"), ("at the end", 9, "countq")];

    for (case, offset, name) in cases {
        let mut editor = colored_model("int count = total;", &[("int", KEYWORD)], &[("count", LOCAL), ("total", Classification::FIELD)]);
        editor.set_selection(caret(offset));

        // Act
        editor.insert_text("q").expect("the edit applies");

        // Assert
        editor.apply_classification_update(update_of_words(&editor, &[("int", KEYWORD)]), editor.version());
        assert_eq!(colored_words_of(&editor), [format!("int:keyword {name}:variable.local total:field")], "case: {case}");
    }
}

/// Covers SYNTAX-004.
#[test]
fn insert_text_when_a_character_splits_a_name_should_leave_both_parts_their_color() {
    // Arrange
    let cases = [
        (" ", vec!["cou:variable.local nt:variable.local total:field"]),
        (".", vec!["cou:variable.local .:operator nt:variable.local total:field"]),
        ("\n", vec!["cou:variable.local", "nt:variable.local total:field"]),
    ];

    for (typed, expected) in cases {
        let mut editor = colored_model("count = total;", &[], &[("count", LOCAL), ("total", Classification::FIELD)]);
        editor.set_selection(caret(3));

        // Act
        editor.insert_text(typed).expect("the edit applies");

        // Assert
        editor.apply_classification_update(update_of_words(&editor, &[(".", Classification::OPERATOR)]), editor.version());
        assert_eq!(colored_words_of(&editor), expected, "typed: {typed:?}");
    }
}

/// Covers SYNTAX-004.
#[test]
fn delete_backward_when_a_name_is_deleted_in_part_or_as_a_whole_should_keep_the_color_of_what_is_left() {
    // Arrange
    let cases = [
        ("the start", 0..1, "ount:variable.local total:field"),
        ("the middle", 1..4, "ct:variable.local total:field"),
        ("the end", 3..5, "cou:variable.local total:field"),
        ("all of it", 0..5, "total:field"),
    ];

    for (case, deleted, expected) in cases {
        let mut editor = colored_model("count = total;", &[], &[("count", LOCAL), ("total", Classification::FIELD)]);
        editor.set_selection(Selection::new(ByteOffset::new(deleted.start), ByteOffset::new(deleted.end)));

        // Act
        editor.delete_backward().expect("the edit applies");

        // Assert
        assert_eq!(colored_words_of(&editor), [expected], "case: {case}");
    }
}

/// Covers SYNTAX-004.
#[test]
fn insert_text_when_a_name_becomes_a_keyword_or_a_number_should_show_the_color_of_the_syntax_pass() {
    // Arrange
    let cases = [
        ("fo = total;", 2..2, "r", ("for", Classification::KEYWORD_CONTROL), "for:keyword.control total:field"),
        ("x1 = total;", 0..1, "2", ("21", Classification::NUMBER), "21:number total:field"),
    ];

    for (text, replaced, typed, syntax, expected) in cases {
        let mut editor = colored_model(text, &[], &[("fo", LOCAL), ("x1", LOCAL), ("total", Classification::FIELD)]);
        editor.set_selection(Selection::new(ByteOffset::new(replaced.start), ByteOffset::new(replaced.end)));

        // Act
        editor.insert_text(typed).expect("the edit applies");

        // Assert
        editor.apply_classification_update(update_of_words(&editor, &[syntax]), editor.version());
        assert_eq!(colored_words_of(&editor), [expected], "text: {text}");
    }
}

/// Covers SYNTAX-004: only a keyword that the edit has made takes the place of a name's color.
#[test]
fn insert_text_when_a_name_looked_like_a_keyword_before_should_keep_its_color() {
    // Arrange
    let mut editor = colored_model("_ = total;", &[("_", KEYWORD)], &[("_", LOCAL), ("total", Classification::FIELD)]);
    editor.set_selection(caret(10));

    // Act
    editor.insert_text(" ").expect("the edit applies");

    // Assert
    editor.apply_classification_update(update_of_words(&editor, &[("_", KEYWORD)]), editor.version());
    assert_eq!(colored_words_of(&editor), ["_:variable.local total:field"]);
}

/// Covers SYNTAX-004, SYNTAX-080 and SYNTAX-081.
#[test]
fn insert_text_when_a_comment_or_a_string_begins_before_names_should_show_its_color_as_far_as_it_reaches() {
    // Arrange
    let cases = [
        ("//", ("//total;", Classification::COMMENT), ["count:variable.local //total;:comment", "more:variable.local total:field"]),
        ("/*", ("/*total;\nmore = total;", Classification::COMMENT), ["count:variable.local /*total;:comment", "more:comment =:comment total;:comment"]),
        ("\"", ("\"total;", STRING), ["count:variable.local \"total;:string", "more:variable.local total:field"]),
    ];

    for (typed, syntax, expected) in cases {
        let names = [("count", LOCAL), ("more", LOCAL), ("total", Classification::FIELD)];
        let mut editor = colored_model("count = total;\nmore = total;", &[], &names);
        editor.set_selection(caret(8));

        // Act
        editor.insert_text(typed).expect("the edit applies");

        // Assert
        editor.apply_classification_update(update_of_words(&editor, &[syntax]), editor.version());
        assert_eq!(colored_words_of(&editor), expected, "typed: {typed}");
    }
}

/// Covers SYNTAX-004, SYNTAX-080 and SYNTAX-081.
#[test]
fn delete_backward_when_it_takes_back_the_start_of_a_comment_or_a_string_should_show_the_colors_of_the_names_again() {
    // Arrange
    let cases = [("//", ("//total;", Classification::COMMENT)), ("/*", ("/*total;\nmore = total;", Classification::COMMENT)), ("\"", ("\"total;", STRING))];

    for (typed, syntax) in cases {
        let names = [("count", LOCAL), ("more", LOCAL), ("total", Classification::FIELD)];
        let mut editor = colored_model("count = total;\nmore = total;", &[], &names);
        editor.set_selection(caret(8));
        editor.insert_text(typed).expect("the edit applies");
        editor.apply_classification_update(update_of_words(&editor, &[syntax]), editor.version());
        editor.set_selection(Selection::new(ByteOffset::new(8), ByteOffset::new(8 + typed.len())));

        // Act
        editor.delete_backward().expect("the edit applies");

        // Assert
        editor.apply_classification_update(update_of_words(&editor, &[]), editor.version());
        assert_eq!(colored_words_of(&editor), ["count:variable.local total:field", "more:variable.local total:field"], "typed: {typed}");
    }
}

/// Covers SYNTAX-004 and SYNTAX-081.
#[test]
fn delete_backward_when_the_semantic_pass_knows_the_comment_that_is_taken_back_should_leave_its_text_to_the_syntax_pass() {
    // Arrange
    let comment = [("/*total;\nmore = 1;", Classification::COMMENT)];
    let mut editor = colored_model("count = /*total;\nmore = 1;", &comment, &[("count", LOCAL), comment[0]]);
    editor.set_selection(Selection::new(ByteOffset::new(8), ByteOffset::new(10)));

    // Act
    editor.delete_backward().expect("the edit applies");

    // Assert
    editor.apply_classification_update(update_of_words(&editor, &[("1", Classification::NUMBER)]), editor.version());
    assert_eq!(colored_words_of(&editor), ["count:variable.local", "1:number"]);
}

/// Covers SYNTAX-004.
#[test]
fn insert_text_when_the_new_text_is_beside_a_name_should_leave_it_to_the_syntax_pass() {
    // Arrange
    let cases = [
        ("typed after a name", 5, vec![" ", "7", "x"], "count 7x = total;"),
        ("put after a name", 5, vec!["+7"], "count+7 = total;"),
        ("put before a name", 0, vec!["7 "], "7 count = total;"),
        ("put away from names", 14, vec![" 7"], "count = total; 7"),
    ];

    for (case, offset, pieces, text) in cases {
        let mut editor = colored_model("count = total;", &[], &[("count", LOCAL), ("total", Classification::FIELD)]);
        editor.set_selection(caret(offset));

        // Act
        for piece in pieces {
            editor.insert_text(piece).expect("the edit applies");
        }

        // Assert
        assert_eq!(text_of(&editor), text, "case: {case}");
        assert_eq!(colored_words_of(&editor), ["count:variable.local total:field"], "case: {case}");
    }
}

/// Covers SYNTAX-004.
#[test]
fn insert_text_when_several_carets_are_in_names_should_keep_the_color_of_each_name() {
    // Arrange
    let mut editor = with_carets("count = count + total;", &[(3, 3), (13, 13), (18, 18)]);
    editor.apply_semantic_update(update_of_words(&editor, &[("count", LOCAL), ("total", Classification::FIELD)]), editor.version());

    // Act
    editor.insert_text("q").expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "couqnt = countq + toqtal;");
    assert_eq!(colored_words_of(&editor), ["couqnt:variable.local countq:variable.local toqtal:field"]);
}

/// Covers SYNTAX-004.
#[test]
fn undo_when_an_edit_changed_names_should_color_them_like_typing_as_redo_does() {
    // Arrange
    let comment = [("//count = total;", Classification::COMMENT)];
    let cases = [
        ("a letter at the end of a name", 5..5, "q", &[][..], "countq:variable.local total:field"),
        ("a part of a name deleted", 3..5, "", &[][..], "cou:variable.local total:field"),
        ("a comment", 0..0, "//", &comment[..], "//count:comment =:comment total;:comment"),
    ];

    for (case, replaced, typed, syntax, edited) in cases {
        let mut editor = colored_model("count = total;", &[], &[("count", LOCAL), ("total", Classification::FIELD)]);
        let edit = TextEdit::new(ByteOffset::new(replaced.start)..ByteOffset::new(replaced.end), typed);
        editor.replace_text(vec![edit], None).expect("the edit applies");
        editor.apply_classification_update(update_of_words(&editor, syntax), editor.version());

        // Act
        editor.undo().expect("the undo applies");
        editor.apply_classification_update(update_of_words(&editor, &[]), editor.version());
        let undone = colored_words_of(&editor);
        editor.redo().expect("the redo applies");
        editor.apply_classification_update(update_of_words(&editor, syntax), editor.version());
        let redone = colored_words_of(&editor);

        // Assert
        assert_eq!(undone, ["count:variable.local total:field"], "undone: {case}");
        assert_eq!(redone, [edited], "redone: {case}");
    }
}

/// Covers SYNTAX-004.
#[test]
fn apply_semantic_update_when_a_name_was_edited_since_should_color_what_the_name_is_now() {
    // Arrange
    let comment = [("//count = total;", Classification::COMMENT)];
    let cases = [
        ("in the middle", 3, "q", &[][..], "couqnt:variable.local total:field"),
        ("at the start", 0, "q", &[][..], "qcount:variable.local total:field"),
        ("at the end", 5, "q", &[][..], "countq:variable.local total:field"),
        ("in a comment now", 0, "//", &comment[..], "//count:comment =:comment total;:comment"),
    ];

    for (case, offset, typed, syntax, expected) in cases {
        let mut editor = model("count = total;");
        let (older, older_version) = (update_of_words(&editor, &[("count", LOCAL), ("total", Classification::FIELD)]), editor.version());
        editor.set_selection(caret(offset));
        editor.insert_text(typed).expect("the edit applies");
        editor.apply_classification_update(update_of_words(&editor, syntax), editor.version());

        // Act
        editor.apply_semantic_update(older, older_version);

        // Assert
        assert_eq!(colored_words_of(&editor), [expected], "case: {case}");
    }
}

/// Covers SYNTAX-004.
#[test]
fn apply_semantic_update_when_a_newer_text_was_classified_already_should_keep_what_that_said() {
    // Arrange
    let mut editor = model("count = total;");
    let (older, older_version) = (update_of_words(&editor, &[("count", LOCAL), ("total", Classification::FIELD)]), editor.version());
    editor.set_selection(caret(3));
    editor.insert_text("q").expect("the edit applies");
    editor.apply_semantic_update(update_of_words(&editor, &[("total", Classification::PROPERTY)]), editor.version());

    // Act
    editor.apply_semantic_update(older, older_version);

    // Assert
    assert_eq!(colored_words_of(&editor), ["total:property"], "`couqnt` resolves to nothing, and `total` is a property now");
}

/// Covers SYNTAX-004 and SYNTAX-005.
#[test]
fn insert_text_when_the_line_has_thousands_of_characters_should_keep_the_colors_of_all_its_names() {
    // Arrange
    let text = "count + ".repeat(500);
    let mut editor = colored_model(&text, &[], &[("count", LOCAL)]);
    editor.set_selection(caret(8 * 400 + 3));

    // Act
    editor.insert_text("q").expect("the edit applies");

    // Assert
    let mut expected = vec!["count:variable.local"; 500];
    expected[400] = "couqnt:variable.local";
    assert_eq!(colored_words_of(&editor), [expected.join(" ")]);
}

/// Covers SYNTAX-004.
#[test]
fn insert_text_when_semantic_spans_are_shown_should_keep_those_of_the_edited_line_and_of_the_others() {
    // Arrange
    let mut editor = model("int a;\nint b;");
    let syntax = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: vec![
            ClassifiedSpan { range: ByteOffset::new(0)..ByteOffset::new(3), classification: KEYWORD },
            ClassifiedSpan { range: ByteOffset::new(4)..ByteOffset::new(5), classification: NAME },
        ],
    };
    editor.apply_classification_update(syntax, editor.version());
    let semantic = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [4, 11].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 1), classification: LOCAL }).to_vec(),
    };
    editor.apply_semantic_update(semantic, editor.version());
    editor.set_selection(caret(6));

    // Act
    editor.insert_text("x").expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "int a;x\nint b;");
    assert_eq!(colored_lines_of(&editor), [vec![(0, 3, "keyword"), (4, 5, "variable.local")], vec![(4, 5, "variable.local")]]);
}

/// Covers SYNTAX-004.
#[test]
fn insert_newline_when_semantic_spans_are_shown_should_keep_them_all_and_move_them_with_their_lines() {
    // Arrange
    let mut editor = model("int a;\nint b;");
    let semantic = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [4, 11].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 1), classification: LOCAL }).to_vec(),
    };
    editor.apply_semantic_update(semantic, editor.version());
    editor.set_selection(caret(6));

    // Act
    editor.insert_newline().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "int a;\n\nint b;");
    assert_eq!(colored_lines_of(&editor), [vec![(4, 5, "variable.local")], vec![], vec![(4, 5, "variable.local")]]);
}

/// Covers SYNTAX-004.
#[test]
fn delete_backward_when_a_line_break_between_semantic_lines_is_deleted_should_keep_the_joined_lines_spans() {
    // Arrange
    let mut editor = model("int a;\nint b;\nint c;");
    let semantic = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [4, 11, 18].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 1), classification: LOCAL }).to_vec(),
    };
    editor.apply_semantic_update(semantic, editor.version());
    editor.set_selection(caret(14));

    // Act
    editor.delete_backward().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "int a;\nint b;int c;");
    assert_eq!(colored_lines_of(&editor), [vec![(4, 5, "variable.local")], vec![(4, 5, "variable.local"), (10, 11, "variable.local")]]);
}

/// Covers SYNTAX-004.
#[test]
fn undo_when_semantic_spans_are_shown_should_keep_those_of_the_lines_it_changes() {
    // Arrange
    let mut editor = model("int a;\nint b;");
    editor.set_selection(caret(13));
    editor.insert_text("x").expect("the edit applies");
    let semantic = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: [4, 11].map(|start| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 1), classification: LOCAL }).to_vec(),
    };
    editor.apply_semantic_update(semantic, editor.version());

    // Act
    editor.undo().expect("the undo applies");

    // Assert
    assert_eq!(text_of(&editor), "int a;\nint b;");
    assert_eq!(colored_lines_of(&editor), [vec![(4, 5, "variable.local")], vec![(4, 5, "variable.local")]]);
}

#[test]
fn changed_since_when_text_was_typed_should_return_the_typed_range() {
    // Arrange
    let mut editor = model("abc");
    let before = editor.version();
    editor.set_selection(caret(1));
    editor.insert_text("x").expect("the edit applies");
    editor.insert_text("y").expect("the edit applies");

    // Act
    let change = editor.changed_since(before);

    // Assert
    assert_eq!(change, Ok(Some(TextChange { start: ByteOffset::new(1), old_end: ByteOffset::new(1), new_end: ByteOffset::new(3) })));
    assert_eq!(editor.changed_since(editor.version()), Ok(None));
}

#[test]
fn changed_since_when_the_version_is_newer_than_the_text_should_fail() {
    // Arrange
    let editor = model("abc");

    // Act
    let change = editor.changed_since(TextVersion::new(4));

    // Assert
    assert_eq!(change, Err(crate::EditorError::EditRejected { source: TextError::UnknownVersion { version: TextVersion::new(4), current: editor.version() } }));
}

#[test]
fn changed_places_since_when_two_carets_typed_should_return_each_place() {
    // Arrange
    let mut editor = model("abc\ndef\nghi");
    let before = editor.version();
    editor.set_selection(caret(0));
    editor.add_selection(caret(8));
    editor.insert_text("x").expect("the edit applies");

    // Act
    let changes = editor.changed_places_since(before).expect("the version is known").expect("text was typed");

    // Assert
    let places: Vec<_> = changes.places.iter().map(|place| (place.old.start.get(), place.new.end.get())).collect();
    assert_eq!(places, [(0, 1), (8, 10)]);
}

#[test]
fn changed_places_since_when_the_version_is_newer_than_the_text_should_fail() {
    // Arrange
    let editor = model("abc");

    // Act
    let changes = editor.changed_places_since(TextVersion::new(4));

    // Assert
    assert_eq!(
        changes,
        Err(crate::EditorError::EditRejected { source: TextError::UnknownVersion { version: TextVersion::new(4), current: editor.version() } })
    );
}

#[test]
fn edits_since_when_two_carets_typed_far_apart_should_return_each_edit_by_itself() {
    // Arrange
    let mut editor = model("abc\ndef\nghi");
    let before = editor.version();
    editor.set_selection(caret(0));
    editor.add_selection(caret(8));
    editor.insert_text("x").expect("the edit applies");

    // Act
    let edits = editor.edits_since(before);

    // Assert
    assert_eq!(text_of(&editor), "xabc\ndef\nxghi");
    assert_eq!(edits, Ok(vec![TextEdit::insert(ByteOffset::new(0), "x"), TextEdit::insert(ByteOffset::new(8), "x")]));
    assert_eq!(editor.edits_since(editor.version()), Ok(Vec::new()));
}

#[test]
fn edits_since_when_the_version_is_newer_than_the_text_should_fail() {
    // Arrange
    let editor = model("abc");

    // Act
    let edits = editor.edits_since(TextVersion::new(4));

    // Assert
    assert_eq!(edits, Err(crate::EditorError::EditRejected { source: TextError::UnknownVersion { version: TextVersion::new(4), current: editor.version() } }));
}

#[test]
fn map_offset_when_text_was_inserted_before_the_offset_should_move_it_by_the_insertion() {
    // Arrange
    let mut editor = model("abc");
    let before = editor.version();
    editor.set_selection(caret(0));
    editor.insert_text("xy").expect("the edit applies");

    // Act
    let mapped = editor.map_offset(ByteOffset::new(2), before, Bias::Left);

    // Assert
    assert_eq!(mapped, Ok(ByteOffset::new(4)));
}

#[test]
fn map_offset_when_text_was_inserted_at_the_offset_should_keep_to_the_bias_side() {
    // Arrange
    let mut editor = model("abc");
    let before = editor.version();
    editor.set_selection(caret(1));
    editor.insert_text("x").expect("the edit applies");

    // Act
    let mapped = (editor.map_offset(ByteOffset::new(1), before, Bias::Left), editor.map_offset(ByteOffset::new(1), before, Bias::Right));

    // Assert
    assert_eq!(mapped, (Ok(ByteOffset::new(1)), Ok(ByteOffset::new(2))));
}

#[test]
fn map_offset_when_the_version_is_newer_than_the_text_should_fail() {
    // Arrange
    let editor = model("abc");

    // Act
    let mapped = editor.map_offset(ByteOffset::new(1), TextVersion::new(9), Bias::Left);

    // Assert
    assert_eq!(mapped, Err(crate::EditorError::EditRejected { source: TextError::UnknownVersion { version: TextVersion::new(9), current: editor.version() } }));
}

#[test]
fn replace_text_when_several_edits_are_given_should_apply_them_as_one_undo_step() {
    // Arrange
    let mut editor = model("class A\nPl\n");
    let edits = vec![TextEdit::insert(ByteOffset::new(0), "using B;\n"), TextEdit::new(ByteOffset::new(8)..ByteOffset::new(10), "Plane")];

    // Act
    editor.replace_text(edits, None).expect("the edits apply");
    let replaced = (text_of(&editor), editor.selection());
    editor.undo().expect("the undo applies");

    // Assert
    assert_eq!(replaced, ("using B;\nclass A\nPlane\n".to_owned(), caret(22)), "the caret goes after the last edit's text");
    assert_eq!(text_of(&editor), "class A\nPl\n", "one undo removes every edit");
}

#[test]
fn replace_text_when_a_caret_is_given_should_put_the_caret_there() {
    // Arrange
    let mut editor = model("ab");
    let edits = vec![TextEdit::new(ByteOffset::new(0)..ByteOffset::new(2), "f()")];

    // Act
    editor.replace_text(edits, Some(ByteOffset::new(2))).expect("the edit applies");

    // Assert
    assert_eq!((text_of(&editor), editor.selection()), ("f()".to_owned(), caret(2)));
}

#[test]
fn replace_text_when_the_caret_is_not_a_position_of_the_new_text_should_put_it_after_the_last_edit() {
    // Arrange
    let mut editor = model("ab");
    let edits = vec![TextEdit::new(ByteOffset::new(0)..ByteOffset::new(1), "\u{e9}")];

    // Act
    editor.replace_text(edits, Some(ByteOffset::new(1))).expect("the edit applies");
    let inside_a_character = editor.selection();
    editor.replace_text(vec![TextEdit::insert(ByteOffset::new(0), "x")], Some(ByteOffset::new(99))).expect("the edit applies");

    // Assert
    assert_eq!(inside_a_character, caret(2));
    assert_eq!((text_of(&editor), editor.selection()), ("x\u{e9}b".to_owned(), caret(1)), "past the end of the text");
}

/// Covers COMPLETION-184 and EDITOR-100: every caret and selection goes where the caller says, in one step.
#[test]
fn replace_text_around_carets_when_there_are_several_should_keep_all_of_them() {
    // Arrange
    let mut editor = model("Pl Pl\nab");
    let before = Selections::from_selections([caret(2), caret(5), Selection::new(ByteOffset::new(8), ByteOffset::new(6))], 1);
    editor.set_selections(&before);
    let edits = [(0, 2), (3, 5)].map(|(start, end)| TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), "Plane")).to_vec();

    // Act
    let replaced = editor.replace_text_around_carets(edits, false, |offset| ByteOffset::new(offset.get() + if offset.get() < 5 { 3 } else { 6 }));
    let (text, selections) = (text_of(&editor), editor.selections().clone());
    editor.undo().expect("the undo applies");

    // Assert
    let expected = Selections::from_selections([caret(5), caret(11), Selection::new(ByteOffset::new(14), ByteOffset::new(12))], 1);
    assert_eq!((replaced, text.as_str(), selections), (Ok(()), "Plane Plane\nab", expected));
    assert_eq!((text_of(&editor).as_str(), editor.selections()), ("Pl Pl\nab", &before), "one undo takes everything back");
}

/// Covers EDITOR-130: a caret at the indentation of an empty line that no edit is at stays there, and a place that the new text does not have is its end.
#[test]
fn replace_text_around_carets_when_a_caret_is_past_the_end_of_its_line_should_keep_it_there() {
    // Arrange
    let mut editor = model("    call();");
    editor.set_selection(caret(11));
    editor.insert_newline().expect("the edit applies");
    let place = |offset: ByteOffset| ByteOffset::new(offset.get() + 1);

    // Act
    editor.replace_text_around_carets(vec![TextEdit::insert(ByteOffset::new(0), "x")], false, place).expect("the edit applies");
    let kept = (editor.selection(), virtual_heads_of(&editor));
    editor.replace_text_around_carets(vec![TextEdit::insert(ByteOffset::new(0), "x")], false, |_| ByteOffset::new(99)).expect("the edit applies");

    // Assert
    assert_eq!(kept, (caret(13), vec![4]));
    assert_eq!(editor.selection(), caret(14));
}

/// Covers COMPLETION-185 and EDITOR-131: the blanks and what a completion puts behind them are one step.
#[test]
fn write_blanks_before_carets_when_a_caret_is_past_the_end_of_its_line_should_write_them_in_the_step_of_the_completion() {
    // Arrange
    let mut editor = model("    call();");
    editor.set_selection(caret(11));
    editor.insert_newline().expect("the edit applies");
    let before = text_of(&editor);

    // Act
    let is_written = editor.write_blanks_before_carets().expect("the edit applies");
    let written = (text_of(&editor), editor.selection(), virtual_heads_of(&editor));
    let edit = TextEdit::insert(ByteOffset::new(16), "Plane");
    editor.replace_text_around_carets(vec![edit], true, |offset| ByteOffset::new(offset.get() + 5)).expect("the edit applies");
    let replaced = text_of(&editor);
    editor.undo().expect("the undo applies");

    // Assert
    assert!(is_written);
    assert_eq!(written, ("    call();\n    ".to_owned(), caret(16), vec![0]));
    assert_eq!(replaced, "    call();\n    Plane");
    assert_eq!((text_of(&editor), virtual_heads_of(&editor)), (before, vec![4]), "one undo takes both back");
}

#[test]
fn write_blanks_before_carets_when_no_caret_is_past_its_line_or_text_is_selected_should_change_nothing() {
    for selection in [caret(2), Selection::new(ByteOffset::new(0), ByteOffset::new(2))] {
        // Arrange
        let mut editor = model("ab");
        editor.set_selection(selection);

        // Act
        let is_written = editor.write_blanks_before_carets();

        // Assert
        assert_eq!((is_written, text_of(&editor), editor.selection()), (Ok(false), "ab".to_owned(), selection));
        assert_eq!(editor.undo_step_count(), 0);
    }
}

#[test]
fn replace_text_around_carets_when_the_edits_overlap_should_fail_and_leave_the_text() {
    // Arrange
    let mut editor = model("abcdef");
    let edits = vec![TextEdit::new(ByteOffset::new(0)..ByteOffset::new(3), "x"), TextEdit::new(ByteOffset::new(2)..ByteOffset::new(4), "y")];

    // Act
    let replaced = editor.replace_text_around_carets(edits, false, |offset| offset);

    // Assert
    assert_eq!(replaced, Err(crate::EditorError::EditRejected { source: TextError::OverlappingEdits { offset: ByteOffset::new(2) } }));
    assert_eq!(text_of(&editor), "abcdef");
}

#[test]
fn replace_text_when_the_edits_overlap_should_fail_and_leave_the_text() {
    // Arrange
    let mut editor = model("abcdef");
    let edits = vec![TextEdit::new(ByteOffset::new(0)..ByteOffset::new(3), "x"), TextEdit::new(ByteOffset::new(2)..ByteOffset::new(4), "y")];

    // Act
    let replaced = editor.replace_text(edits, None);

    // Assert
    assert_eq!(replaced, Err(crate::EditorError::EditRejected { source: TextError::OverlappingEdits { offset: ByteOffset::new(2) } }));
    assert_eq!(text_of(&editor), "abcdef");
}

/// Covers EDITOR-066 and EDITOR-130.
#[test]
fn insert_newline_when_only_white_space_follows_the_caret_should_leave_the_new_line_empty() {
    // Arrange
    let mut editor = model("    call();   ");
    editor.set_selection(caret(11));

    // Act
    editor.insert_newline().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "    call();\n", "the white space after the caret is removed from the broken line");
    assert_eq!((editor.selection(), virtual_heads_of(&editor)), (caret(12), vec![4]));
}

/// Covers EDITOR-066.
#[test]
fn insert_newline_when_text_follows_the_caret_should_move_it_to_the_new_line_after_real_indentation_and_put_the_caret_before_it() {
    // Arrange
    let tabs = EditorSettings { indentation: Indentation::Tabs, ..EditorSettings::default() };
    let cases = [
        ("spaces, with white space before the moved text", EditorSettings::default(), "    call(a, b);", 11, "    call(a,\n    b);", 16),
        ("spaces, with the text right after the caret", EditorSettings::default(), "    ab", 5, "    a\n    b", 10),
        ("tabs", tabs, "\tcall(a, b);", 8, "\tcall(a,\n\tb);", 10),
    ];

    for (case, settings, text, clicked, expected_text, expected_head) in cases {
        let mut editor = EditorModel::new(text, LineEnding::LineFeed, settings);
        editor.set_selection(caret(clicked));

        // Act
        editor.insert_newline().expect("the edit applies");

        // Assert
        assert_eq!(
            (text_of(&editor), editor.selection(), virtual_heads_of(&editor)),
            (expected_text.to_owned(), caret(expected_head), vec![0]),
            "case: {case}"
        );
    }
}

/// Covers EDITOR-066 and EDITOR-130.
#[test]
fn insert_newline_when_there_are_several_carets_should_put_each_at_its_new_line_indentation() {
    // Arrange
    let mut editor = with_carets("    a\n    b", &[(5, 5), (11, 11)]);

    // Act
    editor.insert_newline().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "    a\n\n    b\n");
    assert_eq!(carets_of(&editor), [(6, 6), (13, 13)]);
    assert_eq!(virtual_heads_of(&editor), [4, 4]);
}

/// Covers EDITOR-129 and EDITOR-130.
#[test]
fn set_selection_when_the_caret_is_placed_on_an_empty_line_should_stand_at_the_indentation_of_the_line_above_without_editing() {
    // Arrange
    let mut editor = model("    alpha\n\n    beta");

    // Act
    editor.set_selection(caret(10));

    // Assert
    assert_eq!(editor.selection(), caret(10));
    assert_eq!(virtual_heads_of(&editor), [4]);
    assert_eq!(editor.caret_character_column(), 4);
    assert_eq!(text_of(&editor), "    alpha\n\n    beta");
    assert!(!editor.is_modified());
    assert!(!editor.can_undo());
}

/// Covers EDITOR-129 and EDITOR-130.
#[test]
fn set_selection_when_a_line_is_empty_or_white_space_should_stand_at_the_needed_indentation_only_when_the_line_is_shorter() {
    // Arrange
    let cases = [
        ("an empty line below empty lines", "    alpha\n\n\n", 11, 11, 4),
        ("an empty last line", "    alpha\n", 10, 10, 4),
        ("an empty first line, with nothing above", "\n    alpha", 0, 0, 0),
        ("white space shorter than needed, clicked at its start", "    alpha\n  \nbeta", 10, 12, 2),
        ("white space shorter than needed, clicked at its end", "    alpha\n  \nbeta", 12, 12, 2),
        ("white space as long as needed", "    alpha\n    \nbeta", 11, 11, 0),
        ("white space longer than needed", "    alpha\n        \nbeta", 12, 12, 0),
    ];

    for (case, text, clicked, expected_head, expected_columns_past_end) in cases {
        let mut editor = model(text);

        // Act
        editor.set_selection(caret(clicked));

        // Assert
        assert_eq!((editor.selection(), virtual_heads_of(&editor)), (caret(expected_head), vec![expected_columns_past_end]), "case: {case}");
    }
}

/// Covers EDITOR-130.
#[test]
fn move_caret_when_moving_down_through_an_empty_line_should_stand_at_its_indentation_then_return_to_the_goal_column() {
    // Arrange
    let mut editor = model("    alpha beta gamma\n\n    delta epsilon zeta");
    editor.set_selection(caret(14));

    // Act
    editor.move_caret(Movement::Down, SelectionMode::Move);
    let on_empty_line = (editor.selection(), virtual_heads_of(&editor));
    editor.move_caret(Movement::Down, SelectionMode::Move);

    // Assert
    assert_eq!(on_empty_line, (caret(21), vec![4]));
    assert_eq!((editor.selection(), virtual_heads_of(&editor)), (caret(36), vec![0]));
}

/// Covers EDITOR-130.
#[test]
fn move_caret_when_moving_up_through_an_empty_line_should_stand_at_its_indentation_then_return_to_the_goal_column() {
    // Arrange
    let mut editor = model("    alpha beta gamma\n\n    delta epsilon zeta");
    editor.set_selection(caret(36));

    // Act
    editor.move_caret(Movement::Up, SelectionMode::Move);
    let on_empty_line = (editor.selection(), virtual_heads_of(&editor));
    editor.move_caret(Movement::Up, SelectionMode::Move);

    // Assert
    assert_eq!(on_empty_line, (caret(21), vec![4]));
    assert_eq!((editor.selection(), virtual_heads_of(&editor)), (caret(14), vec![0]));
}

/// Covers EDITOR-131.
#[test]
fn insert_text_when_typing_at_the_indentation_of_an_empty_line_should_fill_it_with_spaces_as_one_undo_step() {
    // Arrange
    let mut editor = model("    alpha\n\n    beta");
    editor.set_selection(caret(10));

    // Act
    editor.insert_text("x").expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "    alpha\n    x\n    beta");
    assert_eq!((editor.selection(), virtual_heads_of(&editor)), (caret(15), vec![0]));
    assert_eq!(editor.undo(), Ok(true));
    assert_eq!(text_of(&editor), "    alpha\n\n    beta", "one undo takes back the filling and the typed text together");
}

/// Covers EDITOR-131.
#[test]
fn insert_text_when_the_file_is_indented_with_tabs_should_fill_the_indentation_with_tabs_then_spaces() {
    // Arrange
    let tabs = EditorSettings { indentation: Indentation::Tabs, ..EditorSettings::default() };
    let cases = [
        ("whole tab stops", tabs, "\talpha\n\n\tbeta", 7, "\talpha\n\tx\n\tbeta"),
        ("a tab stop and two columns", EditorSettings { indent_size: 2, ..tabs }, "\t  alpha\n\nbeta", 9, "\t  alpha\n\t  x\nbeta"),
    ];

    for (case, settings, text, clicked, expected) in cases {
        let mut editor = EditorModel::new(text, LineEnding::LineFeed, settings);
        editor.set_selection(caret(clicked));

        // Act
        editor.insert_text("x").expect("the edit applies");

        // Assert
        assert_eq!(text_of(&editor), expected, "case: {case}");
    }
}

/// Covers EDITOR-131.
#[test]
fn insert_text_when_the_line_holds_white_space_shorter_than_needed_should_fill_it_up_to_the_caret() {
    // Arrange
    let mut editor = model("    alpha\n  \n    beta");
    editor.set_selection(caret(10));

    // Act
    editor.insert_text("x").expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "    alpha\n    x\n    beta");
}

/// Covers EDITOR-131.
#[test]
fn insert_text_when_the_line_holds_white_space_of_another_kind_should_replace_it_with_the_files_kind() {
    // Arrange
    let tabs = EditorSettings { indentation: Indentation::Tabs, ..EditorSettings::default() };
    let cases = [
        ("spaces in a file indented with tabs", tabs, "\talpha\n  \n\tbeta", 7, "\talpha\n\tx\n\tbeta"),
        ("a tab in a file indented with spaces", EditorSettings::default(), "        alpha\n\t\nbeta", 14, "        alpha\n        x\nbeta"),
    ];

    for (case, settings, text, clicked, expected) in cases {
        let mut editor = EditorModel::new(text, LineEnding::LineFeed, settings);
        editor.set_selection(caret(clicked));

        // Act
        editor.insert_text("x").expect("the edit applies");

        // Assert
        assert_eq!(text_of(&editor), expected, "case: {case}");
    }
}

/// Covers EDITOR-131.
#[test]
fn paste_when_the_caret_stands_at_the_indentation_of_an_empty_line_should_fill_it_before_the_pasted_text() {
    // Arrange
    let mut editor = model("    alpha\n\n    beta");
    editor.set_selection(caret(10));

    // Act
    editor.paste(&CopiedText { text: "y".to_owned(), is_whole_line: false }).expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "    alpha\n    y\n    beta");
}

/// Covers EDITOR-130 and EDITOR-131.
#[test]
fn move_caret_when_leaving_the_indentation_of_an_empty_line_without_typing_should_leave_the_line_as_it_was() {
    // Arrange
    let mut editor = model("    alpha\n\n    beta");
    editor.set_selection(caret(10));

    // Act
    editor.move_caret(Movement::Down, SelectionMode::Move);

    // Assert
    assert_eq!(text_of(&editor), "    alpha\n\n    beta");
    assert!(!editor.is_modified());
    assert!(!editor.can_undo());
}

/// Covers EDITOR-132.
#[test]
fn move_caret_when_home_or_end_is_pressed_at_the_indentation_of_an_empty_line_should_keep_the_caret_there() {
    // Arrange
    let movements = [Movement::LineStart, Movement::LineEnd];

    for movement in movements {
        let mut editor = model("    alpha\n\n    beta");
        editor.set_selection(caret(10));

        // Act
        editor.move_caret(movement, SelectionMode::Move);

        // Assert
        assert_eq!((editor.selection(), virtual_heads_of(&editor)), (caret(10), vec![4]), "movement: {movement:?}");
    }
}

/// Covers EDITOR-132.
#[test]
fn move_caret_when_left_or_right_is_pressed_at_the_indentation_of_an_empty_line_should_go_to_the_neighboring_line() {
    // Arrange
    let cases = [("left, to the end of the line above", Movement::Left, 9), ("right, to the start of the line below", Movement::Right, 11)];

    for (case, movement, expected_head) in cases {
        let mut editor = model("    alpha\n\n    beta");
        editor.set_selection(caret(10));

        // Act
        editor.move_caret(movement, SelectionMode::Move);

        // Assert
        assert_eq!((editor.selection(), virtual_heads_of(&editor)), (caret(expected_head), vec![0]), "case: {case}");
    }
}

/// Covers EDITOR-132.
#[test]
fn delete_backward_when_the_caret_stands_at_the_indentation_of_an_empty_line_should_drop_the_indentation_without_editing() {
    // Arrange
    let mut editor = model("    alpha\n\n    beta");
    editor.set_selection(caret(10));
    let version = editor.version();

    // Act
    editor.delete_backward().expect("the edit applies");

    // Assert
    assert_eq!((editor.selection(), virtual_heads_of(&editor)), (caret(10), vec![0]));
    assert_eq!(text_of(&editor), "    alpha\n\n    beta");
    assert_eq!(editor.version(), version);
    assert!(!editor.can_undo());
}

/// Covers EDITOR-132.
#[test]
fn delete_backward_when_the_indentation_was_dropped_should_delete_the_line_break() {
    // Arrange
    let mut editor = model("    alpha\n\n    beta");
    editor.set_selection(caret(10));
    editor.delete_backward().expect("the edit applies");

    // Act
    editor.delete_backward().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "    alpha\n    beta");
    assert_eq!(editor.selection(), caret(9));
}

/// Covers EDITOR-132.
#[test]
fn delete_forward_when_the_caret_stands_at_the_indentation_of_an_empty_line_should_join_the_next_line() {
    // Arrange
    let mut editor = model("    alpha\n\n    beta");
    editor.set_selection(caret(10));

    // Act
    editor.delete_forward().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "    alpha\n    beta");
    assert_eq!((editor.selection(), virtual_heads_of(&editor)), (caret(10), vec![0]), "the caret stays at the line's real end, before the joined text");
}

/// Covers EDITOR-066 and EDITOR-132.
#[test]
fn insert_newline_when_the_caret_stands_at_the_indentation_of_an_empty_line_should_put_the_caret_at_the_new_line_indentation() {
    // Arrange
    let mut editor = model("    alpha\n\n    beta");
    editor.set_selection(caret(10));

    // Act
    editor.insert_newline().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "    alpha\n\n\n    beta");
    assert_eq!((editor.selection(), virtual_heads_of(&editor)), (caret(11), vec![4]));
}

#[test]
fn indent_when_the_caret_stands_at_the_indentation_of_an_empty_line_should_fill_it_and_indent_from_that_column() {
    // Arrange
    let mut editor = model("        alpha\n\n");
    editor.set_selection(caret(14));

    // Act
    editor.indent().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "        alpha\n            \n");
    assert_eq!((editor.selection(), virtual_heads_of(&editor)), (caret(26), vec![0]));
}

#[test]
fn move_caret_when_several_carets_stand_at_the_indentation_of_new_lines_should_move_as_at_a_line_end() {
    // Arrange
    let mut editor = with_carets("    a\n    b", &[(5, 5), (11, 11)]);
    editor.insert_newline().expect("the edit applies");

    // Act
    editor.move_caret(Movement::Left, SelectionMode::Move);

    // Assert
    assert_eq!(carets_of(&editor), [(5, 5), (12, 12)]);
    assert_eq!(virtual_heads_of(&editor), [0, 0]);
}

#[test]
fn clear_selection_when_column_carets_stand_past_an_empty_line_should_leave_the_primary_at_the_line_end() {
    // Arrange
    let mut editor = model("    alpha\n\n");
    editor.select_column_rectangle((LineIndex::new(0), 6), (LineIndex::new(1), 6));

    // Act
    editor.clear_selection();

    // Assert
    assert_eq!((editor.selection(), virtual_heads_of(&editor)), (caret(10), vec![0]));
}

#[test]
fn insert_text_when_a_pair_was_undone_and_redone_should_not_step_over_its_closer() {
    // Arrange
    let mut editor = model("");
    editor.set_bracket_pairs(&[BracketPair { open: '(', close: ')' }]);
    editor.insert_text("(").expect("the edit applies");
    editor.undo().expect("the undo applies");
    editor.redo().expect("the redo applies");

    // Act
    editor.insert_text(")").expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "())");
}

#[test]
fn delete_backward_when_an_edit_removed_the_opening_character_should_forget_the_pair() {
    // Arrange
    let mut editor = model("x");
    editor.set_bracket_pairs(&[BracketPair { open: '(', close: ')' }]);
    editor.set_selection(caret(1));
    editor.insert_text("(").expect("the edit applies");
    editor.replace_text(vec![TextEdit::new(ByteOffset::new(1)..ByteOffset::new(2), "[".to_owned())], Some(ByteOffset::new(2))).expect("the edit applies");

    // Act
    editor.delete_backward().expect("the edit applies");

    // Assert
    assert_eq!(text_of(&editor), "x)");
}

#[test]
fn insert_text_when_typing_inside_a_pair_should_keep_it_until_the_closer_is_typed() {
    // Arrange
    let mut editor = model("");
    editor.set_bracket_pairs(&[BracketPair { open: '(', close: ')' }]);
    editor.insert_text("(").expect("the edit applies");
    editor.insert_text("a").expect("the edit applies");
    editor.insert_text("b").expect("the edit applies");

    // Act
    editor.insert_text(")").expect("the edit applies");

    // Assert
    assert_eq!((text_of(&editor), editor.selection()), ("(ab)".to_owned(), caret(4)));
}

#[test]
fn moved_before_insertions_when_offsets_meet_insertions_and_replacements_should_keep_before_insertions_and_go_to_replacement_starts() {
    // Arrange
    let edits = [TextEdit::insert(ByteOffset::new(2), "ab".to_owned()), TextEdit::new(ByteOffset::new(4)..ByteOffset::new(7), "x".to_owned())];
    let cases = [
        ("before every edit", 1, 1),
        ("right where text is inserted", 2, 2),
        ("between the edits", 3, 5),
        ("at the start of the replaced text", 4, 6),
        ("inside the replaced text", 5, 6),
        ("at the end of the replaced text", 7, 7),
        ("after every edit", 9, 9),
    ];

    for (case, offset, expected) in cases {
        // Act
        let moved = moved_before_insertions(ByteOffset::new(offset), &edits);

        // Assert
        assert_eq!(moved, ByteOffset::new(expected), "case: {case}");
    }
}

#[test]
fn insert_text_when_one_caret_is_empty_and_another_selects_text_should_pair_at_the_caret_and_wrap_the_selection() {
    // Arrange
    let mut editor = with_carets("word a", &[(0, 4), (6, 6)]);
    editor.set_bracket_pairs(&[BracketPair { open: '(', close: ')' }]);

    // Act
    editor.insert_text("(").expect("the edit applies");

    // Assert
    assert_eq!((text_of(&editor), carets_of(&editor)), ("(word) a()".to_owned(), vec![(1, 5), (9, 9)]));
    editor.undo().expect("the undo applies");
    assert_eq!(text_of(&editor), "(word) a(", "the first undo takes back only the closer the empty caret got");
    editor.undo().expect("the undo applies");
    assert_eq!(text_of(&editor), "word a", "the second undo takes back the opening character and the wrapping");
}

#[test]
fn insert_newline_when_only_one_of_two_carets_is_between_braces_should_lay_out_its_block_and_leave_the_other_caret_after_its_break() {
    // Arrange
    let mut editor = with_carets("ab\nx {}", &[(1, 1), (6, 6)]);
    editor.set_bracket_pairs(&[BracketPair { open: '{', close: '}' }]);
    editor.set_opening_brace_style(OpeningBraceStyle::OwnLine);

    // Act
    editor.insert_newline().expect("the edit applies");

    // Assert
    assert_eq!((text_of(&editor), carets_of(&editor)), ("a\nb\nx\n{\n\n}".to_owned(), vec![(2, 2), (8, 8)]));
    editor.undo().expect("the undo applies");
    assert_eq!(text_of(&editor), "a\nb\nx {\n}", "the first undo takes back only the block's layout");
}

/// Returns the names of every step `editor` can undo and redo, each list starting with the step that comes first.
fn step_names_of(editor: &EditorModel) -> (Vec<&'static str>, Vec<&'static str>) {
    (editor.undo_step_names(0..editor.undo_step_count()), editor.redo_step_names(0..editor.redo_step_count()))
}

/// Returns everything undoing and redoing changes: the text, the selections, how many columns past their line's end they stand, the steps that are left and
/// whether the document counts as changed.
fn whole_state_of(editor: &EditorModel) -> impl PartialEq + Debug + use<> {
    (text_of(editor), editor.selections().clone(), virtual_heads_of(editor), step_names_of(editor), editor.is_modified())
}

/// A step of an editing session with several carets.
#[derive(Debug, Clone)]
enum SessionAction {
    /// Edits the text.
    Edit(Action),
    /// Puts a caret at each of these fractions of the text, in thousandths, the last one primary.
    PlaceCarets(Vec<usize>),
    /// Undoes one step.
    Undo,
    /// Redoes one step.
    Redo,
    /// Saves the document.
    Save,
}

/// Returns the actions of an editing session, most of them edits.
fn session_actions() -> impl Strategy<Value = Vec<SessionAction>> {
    let edit = prop_oneof![
        prop::char::range('a', 'f').prop_map(Action::Type),
        Just(Action::Type('(')),
        Just(Action::Type('}')),
        Just(Action::Newline),
        Just(Action::Backspace),
        Just(Action::DeleteWord),
        Just(Action::Indent),
        Just(Action::Outdent),
        Just(Action::Cut),
    ];
    let action = prop_oneof![
        8 => edit.prop_map(SessionAction::Edit),
        3 => prop::collection::vec(0_usize..=1000, 1..4).prop_map(SessionAction::PlaceCarets),
        2 => Just(SessionAction::Undo),
        1 => Just(SessionAction::Redo),
        1 => Just(SessionAction::Save),
    ];
    prop::collection::vec(action, 0..40)
}

/// Returns a model of `text`, which closes parentheses, after `actions`.
fn edited(text: &str, actions: &[SessionAction]) -> Result<EditorModel, crate::EditorError> {
    let mut editor = outlined(text);
    editor.set_bracket_pairs(&[BracketPair { open: '(', close: ')' }]);
    for action in actions {
        match action {
            SessionAction::Edit(edit) => apply(&mut editor, edit)?,
            SessionAction::PlaceCarets(thousandths) => {
                let length = editor.snapshot().length().get();
                let carets = thousandths.iter().map(|fraction| caret(length * fraction / 1000));
                editor.set_selections(&Selections::from_selections(carets, thousandths.len().saturating_sub(1)));
            }
            SessionAction::Undo => {
                editor.undo()?;
            }
            SessionAction::Redo => {
                editor.redo()?;
            }
            SessionAction::Save => editor.mark_saved(),
        }
    }
    Ok(editor)
}

/// Covers UNDOREDO-020 and UNDOREDO-035: the undone steps become the steps to redo, the last one undone first.
#[test]
fn undo_steps_and_redo_steps_when_several_are_taken_should_move_them_to_the_other_list() {
    // Arrange
    let mut editor = model("text");
    editor.insert_text("a").expect("the edit applies");
    editor.insert_newline().expect("the edit applies");
    editor.delete_backward().expect("the edit applies");
    let at_first = step_names_of(&editor);

    // Act
    let undone = editor.undo_steps(2);
    let after_undo = (text_of(&editor), step_names_of(&editor));
    let redone = editor.redo_steps(2);

    // Assert
    assert_eq!(at_first, (vec!["Delete", "New Line", "Typing"], vec![]));
    assert_eq!(undone, Ok(true));
    assert_eq!(after_undo, ("atext".to_owned(), (vec!["Typing"], vec!["New Line", "Delete"])));
    assert_eq!(redone, Ok(true));
    assert_eq!((text_of(&editor), step_names_of(&editor)), ("atext".to_owned(), at_first));
}

/// Covers UNDOREDO-062: more steps than there are is refused, not cut down to what is there.
#[test]
fn undo_steps_and_redo_steps_when_there_are_not_that_many_should_change_nothing() {
    // Arrange
    let mut editor = model("text");
    for text in ["a", "\n", "b"] {
        editor.insert_text(text).expect("the edit applies");
    }
    editor.undo().expect("the undo applies");
    let before = whole_state_of(&editor);
    let (undo_count, redo_count) = (editor.undo_step_count(), editor.redo_step_count());

    for (case, count) in [("none", 0), ("one too many", 1), ("far too many", usize::MAX)] {
        // Act
        let undone = editor.undo_steps(if count == 1 { undo_count + 1 } else { count });
        let redone = editor.redo_steps(if count == 1 { redo_count + 1 } else { count });

        // Assert
        assert_eq!((undone, redone), (Ok(false), Ok(false)), "case: {case}");
        assert_eq!(whole_state_of(&editor), before, "case: {case}");
    }
}

/// Returns the edit that puts `text` in the place of the bytes from `start` to `end`.
fn replacing(start: usize, end: usize, text: &str) -> TextEdit {
    TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), text)
}

/// Covers UNDOREDO-047 for what a feature changes: many places are one step with its name, and the carets stay at their text.
#[test]
fn change_text_when_there_are_many_edits_should_be_one_step_that_keeps_the_carets() {
    // Arrange
    let mut editor = with_carets("one two one", &[(4, 7)]);

    // Act
    let step = editor.change_text(vec![replacing(0, 3, "three"), replacing(8, 11, "")], "Replace");

    // Assert
    assert_eq!((text_of(&editor), carets_of(&editor)), ("three two ".to_owned(), vec![(6, 9)]));
    assert_eq!(step.map(|made| made.into_iter().collect()), Ok(editor.undo_step_ids(0..9)));
    assert_eq!(editor.undo_step_names(0..9), ["Replace"]);
    assert_eq!(editor.undo(), Ok(true));
    assert_eq!((text_of(&editor), carets_of(&editor)), ("one two one".to_owned(), vec![(4, 7)]));
}

#[test]
fn change_text_when_nothing_changes_or_the_edits_do_not_fit_should_make_no_step() {
    for (edits, is_refused) in [(vec![], false), (vec![replacing(0, 1, "a")], false), (vec![replacing(0, 9, "x")], true)] {
        // Arrange
        let mut editor = model("ab");

        // Act
        let step = editor.change_text(edits.clone(), "Replace");

        // Assert
        assert_eq!((step.is_err(), step.ok().flatten()), (is_refused, None), "{edits:?}");
        assert_eq!((text_of(&editor).as_str(), editor.undo_step_count()), ("ab", 0), "{edits:?}");
    }
}

/// Covers PEEK-006 and PEEK-007: a text that follows another changes with it, each place by itself, and leaves nothing to undo.
#[test]
fn follow_edits_when_the_followed_text_changed_in_two_places_should_change_the_text_and_record_no_step() {
    // Arrange
    let mut editor = model("abc\ndef");
    editor.set_selection(caret(5));
    let before = editor.version();

    // Act
    let followed = editor.follow_edits(vec![TextEdit::insert(ByteOffset::new(0), "x"), TextEdit::insert(ByteOffset::new(7), "y")]);

    // Assert
    assert_eq!(followed, Ok(()));
    assert_eq!(text_of(&editor), "xabc\ndefy");
    assert!(editor.version() > before);
    assert_eq!(editor.selection(), caret(6), "the caret stays at its text");
    assert_eq!((editor.undo_step_count(), editor.redo_step_count(), editor.can_undo()), (0, 0, false), "there is nothing to undo in a text that is followed");
    assert!(!editor.is_modified(), "a text that only follows another is not changed here");
}

#[test]
fn follow_edits_when_a_region_is_collapsed_should_leave_it_collapsed() {
    // Arrange
    let mut editor = outlined("a {\n    b;\n}\nc");
    editor.toggle_outlining_at_line(LineIndex::new(0));

    // Act
    let followed = editor.follow_edits(vec![TextEdit::insert(ByteOffset::new(14), "d")]);

    // Assert
    assert_eq!(followed, Ok(()));
    assert_eq!(text_of(&editor), "a {\n    b;\n}\ncd");
    assert_eq!(editor.outlining().display_map().row_count(), 2);
}

#[test]
fn follow_edits_when_a_caret_is_at_a_place_should_keep_it_on_its_side() {
    // Arrange
    let mut editor = with_carets("one two", &[(0, 0), (3, 3), (7, 7)]);

    // Act
    let followed = editor.follow_edits(vec![TextEdit::insert(ByteOffset::new(0), "x"), TextEdit::insert(ByteOffset::new(7), "y")]);

    // Assert
    assert_eq!(followed, Ok(()));
    assert_eq!((text_of(&editor), carets_of(&editor)), ("xone twoy".to_owned(), vec![(0, 0), (4, 4), (8, 8)]), "as a change of many places leaves them");
}

#[test]
fn follow_edits_when_there_is_nothing_to_change_should_keep_the_version() {
    // Arrange
    let cases = [("no edits", vec![]), ("the text that is there", vec![TextEdit::new(ByteOffset::new(0)..ByteOffset::new(1), "a")])];

    for (case, edits) in cases {
        let mut editor = model("abc");
        let before = editor.version();

        // Act
        let followed = editor.follow_edits(edits);

        // Assert
        assert_eq!((followed, editor.version(), text_of(&editor).as_str()), (Ok(()), before, "abc"), "case: {case}");
    }
}

#[test]
fn follow_edits_when_the_edits_do_not_fit_the_text_should_fail_and_change_nothing() {
    // Arrange
    let mut editor = model("abc");
    let before = editor.version();

    // Act
    let followed = editor.follow_edits(vec![TextEdit::delete(ByteOffset::new(2)..ByteOffset::new(9))]);

    // Assert
    assert!(matches!(followed, Err(crate::EditorError::EditRejected { .. })), "unexpected result: {followed:?}");
    assert_eq!((editor.version(), text_of(&editor).as_str()), (before, "abc"));
}

/// Covers UNDOREDO-051: a file that was changed before it was opened loses the change in the editor, and Redo makes it again. Only then the text is that of the
/// file.
#[test]
fn take_back_change_when_there_are_no_steps_should_leave_the_change_to_redo() {
    // Arrange
    let change = ReversibleEdits::new("one two", vec![replacing(0, 3, "three")]).expect("the edit fits");
    let mut editor = with_carets("three two", &[(6, 9)]);

    // Act
    let step = editor.take_back_change(&change, "Replace");

    // Assert
    assert_eq!((text_of(&editor), carets_of(&editor), editor.is_modified()), ("one two".to_owned(), vec![(4, 7)], true));
    assert_eq!(step.map(|taken| taken.into_iter().collect()), Ok(editor.redo_step_ids(0..9)));
    assert_eq!((editor.undo_step_count(), editor.redo_step_names(0..9)), (0, vec!["Replace"]));
    assert_eq!(editor.redo(), Ok(true));
    assert_eq!((text_of(&editor), editor.is_modified()), ("three two".to_owned(), false));
}

#[test]
fn take_back_change_when_there_are_steps_or_it_does_not_fit_should_change_nothing() {
    // Arrange
    let change = ReversibleEdits::new("one two", vec![replacing(4, 7, "twenty")]).expect("the edit fits");
    let mut edited = model("one twenty");
    edited.insert_text("x").expect("the edit applies");
    let mut short = model("one");

    // Act
    let outcomes = (edited.take_back_change(&change, "Replace"), short.take_back_change(&change, "Replace"));

    // Assert
    assert_eq!(outcomes.0, Ok(None));
    assert!(matches!(outcomes.1, Err(crate::EditorError::EditRejected { .. })), "{:?}", outcomes.1);
    assert_eq!((text_of(&edited).as_str(), text_of(&short).as_str()), ("xone twenty", "one"));
    assert_eq!((edited.redo_step_count(), short.redo_step_count()), (0, 0));
}

/// Covers UNDOREDO-026: a list that shows a few rows asks for those alone.
#[test]
fn step_names_when_a_range_is_given_should_return_the_names_at_those_positions() {
    // Arrange
    let mut editor = model("");
    editor.insert_text("a").expect("the edit applies");
    editor.insert_newline().expect("the edit applies");
    editor.indent().expect("the edit applies");
    editor.delete_backward().expect("the edit applies");
    let cases = [(0..1, vec!["Delete"]), (1..3, vec!["Indent", "New Line"]), (3..9, vec!["Typing"]), (4..9, vec![]), (2..2, vec![])];

    for (range, expected) in cases {
        // Act
        let names = editor.undo_step_names(range.clone());

        // Assert
        assert_eq!(names, expected, "case: {range:?}");
    }
}

/// Covers UNDOREDO-038: when a new edit throws the saved point away, the document stays changed although its text is the saved one again.
#[test]
fn undo_steps_when_the_saved_point_was_thrown_away_should_stay_modified_until_saved() {
    // Arrange
    let mut editor = model("");
    editor.insert_text("a").expect("the edit applies");
    editor.mark_saved();
    editor.undo().expect("the undo applies");
    editor.insert_text("a").expect("the edit applies");
    let same_text = (text_of(&editor), editor.is_modified());

    // Act
    editor.undo_steps(1).expect("the undo applies");
    let at_start = editor.is_modified();
    editor.redo_steps(1).expect("the redo applies");
    let redone = editor.is_modified();
    editor.mark_saved();

    // Assert
    assert_eq!(same_text, ("a".to_owned(), true));
    assert_eq!((at_start, redone, editor.is_modified()), (true, true, false));
}

/// Covers UNDOREDO-017: nothing is dropped from a long history.
#[test]
fn undo_steps_when_there_are_thousands_of_steps_should_reach_the_first_one() {
    // Arrange
    let mut editor = model("start");
    for _ in 0..20_000 {
        editor.set_selection(caret(0));
        editor.insert_text("a").expect("the edit applies");
    }
    let count = editor.undo_step_count();

    // Act
    let undone = editor.undo_steps(count);

    // Assert
    assert_eq!((count, undone), (20_000, Ok(true)));
    assert_eq!((text_of(&editor).as_str(), editor.undo_step_count(), editor.redo_step_count()), ("start", 0, 20_000));
}

/// Returns how many columns the widest line of `editor` has that is not hidden, by looking at each of them.
fn widest_shown_line(editor: &EditorModel) -> usize {
    let (snapshot, display) = (editor.snapshot(), editor.outlining().display_map());
    let rows = (0..display.row_count()).map(|row| display.line_of_row(DisplayRow::new(row)));
    rows.filter_map(|line| snapshot.line_text(line)).map(|text| text_columns(&text, editor.settings().tab_size)).max().unwrap_or_default()
}

/// Covers EDITOR-136: the widest line counts wherever it is, in columns, so that a tab counts with what it takes.
#[test]
fn widest_columns_when_a_text_is_opened_should_be_those_of_its_widest_line() {
    let cases = [
        ("", 0),
        ("\n\n", 0),
        ("a\nthree\nto", 5),
        ("four\na\n", 4),
        ("a\nlast", 4),
        ("\tab\nabcde", 6),
        ("a\tb\nabcd", 5),
        ("é𝄞x\nab", 3),
        ("\t\t\nabcdefg", 8),
    ];
    for (text, expected) in cases {
        // Act
        let widest = model(text).widest_columns();

        // Assert
        assert_eq!(widest, expected, "text: {text:?}");
    }
}

/// Covers EDITOR-136: the width follows each edit, also when the widest line gets shorter, is deleted, split or joined, and when that is undone.
#[test]
fn widest_columns_when_the_widest_line_changes_should_go_by_the_widest_one_left() {
    // Arrange
    let mut editor = model("ab\nabcdefgh\nabcde\n");
    let select = |changed: &mut EditorModel, start: usize, end: usize| changed.set_selection(Selection::new(ByteOffset::new(start), ByteOffset::new(end)));
    let mut seen = vec![("opened", editor.widest_columns())];

    // Act
    select(&mut editor, 9, 11);
    editor.delete_backward().expect("the edit applies");
    seen.push(("shorter, but still the widest", editor.widest_columns()));
    editor.delete_lines().expect("the edit applies");
    seen.push(("the widest is deleted", editor.widest_columns()));
    editor.undo().expect("the undo applies");
    seen.push(("the deletion is undone", editor.widest_columns()));
    editor.undo().expect("the undo applies");
    seen.push(("all is undone", editor.widest_columns()));
    editor.redo().expect("the redo applies");
    seen.push(("shorter again", editor.widest_columns()));
    select(&mut editor, 6, 6);
    editor.insert_text("\n").expect("the edit applies");
    seen.push(("the widest is split", editor.widest_columns()));
    select(&mut editor, 2, 3);
    editor.insert_text("1234").expect("the edit applies");
    seen.push(("two lines are joined, with text between them", editor.widest_columns()));

    // Assert
    let expected = [
        ("opened", 8),
        ("shorter, but still the widest", 6),
        ("the widest is deleted", 5),
        ("the deletion is undone", 6),
        ("all is undone", 8),
        ("shorter again", 6),
        ("the widest is split", 5),
        ("two lines are joined, with text between them", 9),
    ];
    assert_eq!(seen, expected, "{:?}", text_of(&editor));
}

/// Covers EDITOR-136: a line hidden in a collapsed region does not count, while the line that the region starts on does.
#[test]
fn widest_columns_when_a_region_is_collapsed_should_leave_out_its_hidden_lines() {
    for (header, hidden, when_collapsed) in [("class A", "    int aLongNameForANumber;", 7), ("class AClassWithALongName", "    int a;", 25)] {
        // Arrange
        let mut editor = outlined(&format!("{header}\n{{\n{hidden}\n}}\n"));
        let before = editor.widest_columns();

        // Act
        editor.toggle_all_outlining();
        let collapsed = editor.widest_columns();
        editor.toggle_all_outlining();

        // Assert
        assert_eq!((before, collapsed, editor.widest_columns()), (header.len().max(hidden.len()), when_collapsed, before), "{header}");
    }
}

/// Something that can change which line is the widest that shows.
#[derive(Debug, Clone)]
enum WidthStep {
    /// Edits the text or moves the caret.
    Edit(Action),
    /// Takes a step back.
    Undo,
    /// Makes a step again.
    Redo,
    /// Collapses or expands the region that starts on a line, given as a fraction of all lines in thousandths.
    Toggle(usize),
    /// Collapses or expands every region.
    ToggleAll,
    /// Finds the regions of the text as it is now.
    FindRegions,
}

/// Returns a run of such steps.
fn width_steps() -> impl Strategy<Value = Vec<WidthStep>> {
    let edits = actions().prop_map(|all| all.into_iter().take(6).map(WidthStep::Edit).collect::<Vec<_>>());
    let others = prop_oneof![
        Just(WidthStep::Undo),
        Just(WidthStep::Redo),
        (0_usize..=1000).prop_map(WidthStep::Toggle),
        Just(WidthStep::ToggleAll),
        Just(WidthStep::FindRegions),
    ];
    let mixed = (edits, prop::collection::vec(others, 1..5)).prop_map(|(steps, more)| [steps, more].concat());
    prop::collection::vec(mixed, 1..8).prop_map(|runs| runs.concat())
}

/// Takes `step` in `editor`.
fn take_width_step(editor: &mut EditorModel, step: &WidthStep) -> Result<(), crate::EditorError> {
    match step {
        WidthStep::Edit(action) => return apply(editor, action),
        WidthStep::Undo => return editor.undo().map(|_| ()),
        WidthStep::Redo => return editor.redo().map(|_| ()),
        WidthStep::Toggle(thousandths) => {
            editor.toggle_outlining_at_line(LineIndex::new(editor.snapshot().line_count() * thousandths / 1000));
        }
        WidthStep::ToggleAll => editor.toggle_all_outlining(),
        WidthStep::FindRegions => {
            let snapshot = editor.snapshot();
            editor.set_regions(BraceStructureProvider.regions(&snapshot), snapshot.version());
        }
    }
    Ok(())
}

proptest! {
    /// Covers EDITOR-136: whatever happens to the text and its regions, the width is the one that looking at every line gives.
    #[test]
    fn widest_columns_when_the_text_and_its_regions_change_should_be_those_of_the_widest_line_that_shows(
        text in "[a-e {}\n\t]{0,80}",
        steps in width_steps(),
    ) {
        // Arrange
        let mut editor = outlined(&text);
        prop_assert_eq!(editor.widest_columns(), widest_shown_line(&editor));

        for step in &steps {
            // Act
            take_width_step(&mut editor, step).expect("every step applies");

            // Assert
            prop_assert_eq!(editor.widest_columns(), widest_shown_line(&editor), "after {:?} in {:?}", step, text_of(&editor));
        }
    }
}

/// Covers QUICKFIND-024: changing text in collapsed regions, as a replacement does, leaves them collapsed.
#[test]
fn change_text_when_the_places_are_in_collapsed_regions_should_keep_them_collapsed() {
    // Arrange
    let mut editor = outlined("a {\n    b;\n}\nc {\n    d;\n}\n");
    editor.toggle_outlining_at_line(LineIndex::new(0));
    editor.toggle_outlining_at_line(LineIndex::new(3));
    let edits = [(8, 9), (21, 22)].map(|(start, end)| TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), "longer")).to_vec();

    // Act
    let changed = editor.change_text(edits, "Change");

    // Assert
    assert!(changed.is_ok_and(|step| step.is_some()));
    assert_eq!(editor.snapshot().to_text(), "a {\n    longer;\n}\nc {\n    longer;\n}\n");
    let collapsed: Vec<bool> = editor.outlining().regions().iter().map(|region| editor.outlining().is_collapsed(&region)).collect();
    assert_eq!(collapsed, [true, true]);
}

/// Covers QUICKFIND-021: a caret right before a place stays there, one right behind it stays behind it, and one inside goes behind it.
#[test]
fn change_text_when_a_caret_is_at_a_place_should_keep_it_on_its_side() {
    for (text, caret_at, expected) in
        [("x ab y", 2, 2), ("x ab y", 4, 8), ("x ab y", 3, 8), ("x ab y", 1, 1), ("x ab y", 5, 9), ("x\nab\ny", 2, 2), ("x\nab\ny", 5, 9)]
    {
        // Arrange
        let mut editor = model(text);
        editor.set_selection(caret(caret_at));

        // Act
        let changed = editor.change_text(vec![TextEdit::new(ByteOffset::new(2)..ByteOffset::new(4), "longer")], "Change");

        // Assert
        assert!(changed.is_ok_and(|step| step.is_some()));
        assert_eq!(editor.selection(), caret(expected), "{text:?} with the caret at {caret_at}");
    }
}

#[test]
fn mark_modified_when_the_text_stands_at_its_save_point_should_count_as_changed_until_saved() {
    // Arrange
    let mut editor = model("text");
    let fresh = editor.is_modified();

    // Act
    editor.mark_modified();
    let marked = editor.is_modified();
    editor.mark_saved();
    let saved = editor.is_modified();

    // Assert
    assert_eq!([fresh, marked, saved], [false, true, false]);
}

/// Covers DOCWELL-042 and AGENTS.md rule 25: an outline found in an earlier version is moved to the current text.
#[test]
fn set_navigation_outline_when_given_a_later_version_should_map_it_to_the_text() {
    // Arrange
    let mut editor = model("class A { int field; }");
    let before = editor.snapshot();
    editor.set_selection(caret(0));
    editor.insert_text(" // note\n").expect("the insertion is valid");
    let found_in_before = NavigationOutline::new(
        vec![NavigationType {
            full_name: "A".to_owned(),
            kind: CompletionItemKind::Class,
            accessibility: Accessibility::Internal,
            declaration: ByteOffset::new(0)..ByteOffset::new(22),
            name: ByteOffset::new(6)..ByteOffset::new(7),
            members: vec![NavigationMember {
                signature: "field".to_owned(),
                name: "field".to_owned(),
                kind: CompletionItemKind::Field,
                accessibility: Accessibility::Private,
                declaration: ByteOffset::new(10)..ByteOffset::new(20),
                name_range: ByteOffset::new(14)..ByteOffset::new(19),
            }],
        }],
        &before,
    );

    // Act
    editor.set_navigation_outline(Some(found_in_before));

    // Assert
    let found = editor.navigation_outline().and_then(|outline| outline.types().first()).expect("the type is kept");
    assert_eq!(found.name.start.get(), 15);
    assert_eq!(found.members.first().map(|member| member.name_range.start.get()), Some(23));
}

/// Covers DOCWELL-042 and AGENTS.md rule 25: an edit moves the outline with the text.
#[test]
fn navigation_outline_when_text_is_edited_should_follow_the_edit() {
    // Arrange
    let mut editor = model("class A { int field; }");
    let snapshot = editor.snapshot();
    editor.set_navigation_outline(Some(NavigationOutline::new(
        vec![NavigationType {
            full_name: "A".to_owned(),
            kind: CompletionItemKind::Class,
            accessibility: Accessibility::Internal,
            declaration: ByteOffset::new(0)..ByteOffset::new(22),
            name: ByteOffset::new(6)..ByteOffset::new(7),
            members: Vec::new(),
        }],
        &snapshot,
    )));
    editor.set_selection(caret(10));

    // Act
    editor.insert_text("x").expect("the insertion is valid");

    // Assert
    let found = editor.navigation_outline().and_then(|outline| outline.types().first()).expect("the type is kept");
    assert_eq!(found.declaration.end.get(), 23);
}

/// Covers SPLIT-012: each pane of a split editor has its own carets, and the model holds those of one pane at a time.
#[test]
fn exchange_carets_when_the_text_is_unchanged_should_swap_the_carets_and_give_them_back() {
    // Arrange
    let mut editor = model("one two three");
    editor.set_selection(Selection::new(ByteOffset::new(4), ByteOffset::new(7)));
    let mut other = PaneCarets::at_start(editor.version());

    // Act
    editor.exchange_carets(&mut other);
    let of_other_pane = carets_of(&editor);
    let kept: Vec<Selection> = other.selections().all().collect();
    editor.exchange_carets(&mut other);

    // Assert
    assert_eq!(of_other_pane, [(0, 0)], "the model edits at the other pane's caret");
    assert_eq!(kept, [Selection::new(ByteOffset::new(4), ByteOffset::new(7))], "the first pane's selection is kept");
    assert_eq!(carets_of(&editor), [(4, 7)], "a second exchange gives the first pane's selection back");
    assert_eq!(carets_of_pane(&editor, &other), [(0, 0)]);
}

/// Covers SPLIT-012: what one pane selected as a rectangle is still a rectangle when the pane gets its carets back.
#[test]
fn exchange_carets_when_a_rectangle_is_selected_should_give_the_rectangle_back() {
    // Arrange
    let mut editor = model("abcd\nefgh\n");
    editor.select_column_rectangle((LineIndex::new(0), 1), (LineIndex::new(1), 3));
    let rectangle = editor.selected_rectangle();
    let mut other = PaneCarets::at_start(editor.version());

    // Act
    editor.exchange_carets(&mut other);
    let of_other_pane = editor.selected_rectangle();
    editor.exchange_carets(&mut other);

    // Assert
    assert!(rectangle.is_some(), "the rectangle is selected");
    assert_eq!(of_other_pane, None, "the other pane has no rectangle");
    assert_eq!(editor.selected_rectangle(), rectangle);
}

/// Covers SPLIT-012 and AGENTS.md rule 25: the carets of the pane that is not edited move along with the text.
#[test]
fn exchange_carets_when_the_text_changed_meanwhile_should_move_the_kept_carets_along() {
    let cases: [KeptCaretsCase; 5] = [
        ("text inserted before it", 0, 0, "abc", (10, 12), (13, 15)),
        ("text inserted behind it", 12, 12, "abc", (4, 6), (4, 6)),
        ("text inserted where it stands", 4, 4, "abc", (4, 4), (4, 4)),
        ("the text around it replaced", 2, 9, "x", (4, 6), (2, 2)),
        ("the text up to its end deleted", 5, 13, "", (13, 13), (5, 5)),
    ];

    for (case, start, end, typed, kept, expected) in cases {
        // Arrange
        let mut editor = model("one two three");
        editor.set_selection(Selection::new(ByteOffset::new(kept.0), ByteOffset::new(kept.1)));
        let mut other = PaneCarets::at_start(editor.version());
        editor.exchange_carets(&mut other);
        editor.set_selection(Selection::new(ByteOffset::new(start), ByteOffset::new(end)));
        editor.insert_text(typed).expect("the edit applies");

        // Act
        let read = carets_of_pane(&editor, &other);
        editor.exchange_carets(&mut other);

        // Assert
        assert_eq!(read, [expected], "case: {case}: reading the carets shows where they are now");
        assert_eq!(carets_of(&editor), [expected], "case: {case}");
        assert_eq!(other.version(), editor.version(), "case: {case}: what was given in exchange belongs to the text as it is");
    }
}

/// Covers SPLIT-012: carets of the other pane that come to stand at one place are one caret.
#[test]
fn exchange_carets_when_the_text_between_kept_carets_was_deleted_should_merge_them() {
    // Arrange
    let mut editor = with_carets("one two three", &[(2, 2), (6, 6)]);
    let mut other = PaneCarets::at_start(editor.version());
    editor.exchange_carets(&mut other);
    editor.set_selection(Selection::new(ByteOffset::new(1), ByteOffset::new(8)));
    editor.insert_text("").expect("the edit applies");

    // Act
    editor.exchange_carets(&mut other);

    // Assert
    assert_eq!(carets_of(&editor), [(1, 1)]);
}

/// Covers SPLIT-012: looking at the carets of the other pane changes nothing.
#[test]
fn selections_of_when_the_text_changed_should_leave_the_kept_carets_and_the_model_as_they_are() {
    // Arrange
    let mut editor = model("one two three");
    let mut other = PaneCarets::at_start(editor.version());
    editor.set_selection(caret(8));
    editor.exchange_carets(&mut other);
    let version = other.version();
    editor.insert_text("zero ").expect("the edit applies");

    // Act
    let read = carets_of_pane(&editor, &other);

    // Assert
    assert_eq!(read, [(13, 13)]);
    assert_eq!(other.version(), version, "the kept carets still belong to the text that they were kept for");
    assert_eq!(carets_of(&editor), [(5, 5)]);
}

/// Covers SPLIT-013: typing that goes on after the focus was in the other pane is a step of its own to undo.
#[test]
fn end_typing_run_when_typing_goes_on_should_undo_the_later_typing_alone() {
    // Arrange
    let mut editor = model("");
    editor.insert_text("a").expect("the edit applies");
    editor.insert_text("b").expect("the edit applies");

    // Act
    editor.end_typing_run();
    editor.insert_text("c").expect("the edit applies");
    editor.undo().expect("the undo applies");

    // Assert
    assert_eq!(text_of(&editor), "ab");
}

/// Covers PEEK-004.
#[test]
fn set_row_gap_when_text_changes_above_should_keep_the_gap_below_its_line() {
    // Arrange
    let mut editor = model("one\ntwo\nthree\nfour\n");
    editor.set_row_gap(Some((LineIndex::new(2), 4)));
    editor.set_selection(caret(0));

    // Act
    editor.insert_text("zero\n").expect("the insertion is valid");

    // Assert
    assert_eq!(editor.row_gap(), Some((LineIndex::new(3), 4)));
    assert_eq!(editor.outlining().display_map().gap_rows_above(DisplayRow::new(4)), 4);
    editor.undo().expect("the step can be undone");
    assert_eq!(editor.row_gap(), Some((LineIndex::new(2), 4)), "undoing the edit moves the gap back");
    editor.set_row_gap(None);
    assert_eq!(editor.row_gap(), None);
}

/// Covers PEEK-021: the rows come without the gap, which stays at its line through edits, undoing and a change that was worked out before, and comes back.
#[test]
fn hide_row_gap_when_text_changes_should_keep_the_gap_out_of_the_rows_until_it_is_shown() {
    // Arrange
    let mut editor = model("one\ntwo\nthree\nfour\n");
    editor.set_row_gap(Some((LineIndex::new(2), 4)));
    let prepared = editor.text_to_change().change(vec![TextEdit::insert(ByteOffset::new(0), "zero\n")]).expect("the edit is valid");
    let gap_of = |shown: &EditorModel| shown.outlining().display_map().gap().map(|gap| (gap.row.get(), gap.rows));

    // Act
    editor.hide_row_gap();
    let hidden = (gap_of(&editor), editor.row_gap());
    let is_taken = editor.takes(&prepared);
    editor.set_selection(caret(0));
    editor.insert_text("zero\n").expect("the insertion is valid");
    let edited = (gap_of(&editor), editor.row_gap());
    editor.undo().expect("the step can be undone");
    let undone = (gap_of(&editor), editor.row_gap());
    editor.show_row_gap();

    // Assert
    assert_eq!(hidden, (None, Some((LineIndex::new(2), 4))));
    assert!(is_taken, "drawing the other pane costs no change that is worked out meanwhile");
    assert_eq!(edited, (None, Some((LineIndex::new(3), 4))));
    assert_eq!(undone, hidden);
    assert_eq!(gap_of(&editor), Some((2, 4)));
}

/// Covers PEEK-004: a change worked out in the background before the gap came would bring the rows without it.
#[test]
fn set_row_gap_when_a_change_was_prepared_before_should_not_let_the_model_take_it() {
    // Arrange
    let mut editor = model("one\ntwo\nthree\n");
    let prepared = editor.text_to_change().change(vec![TextEdit::insert(ByteOffset::new(0), "x")]).expect("the edit is valid");

    // Act
    editor.set_row_gap(Some((LineIndex::new(1), 3)));

    // Assert
    assert!(!editor.takes(&prepared));
}

/// Covers PEEK-006 and PEEK-017: an editor on the text of another shares the snapshot.
#[test]
fn of_snapshot_when_given_the_text_of_another_model_should_hold_that_text_at_its_version() {
    // Arrange
    let mut source = model("class A\n{\n}\n");
    source.set_selection(caret(7));
    source.insert_text(" // edited").expect("the insertion is valid");
    let snapshot = source.snapshot();

    // Act
    let mut copy = EditorModel::of_snapshot(snapshot.clone(), LineEnding::CarriageReturnLineFeed, EditorSettings::default());

    // Assert
    assert_eq!(text_of(&copy), text_of(&source));
    assert_eq!(copy.version(), snapshot.version());
    assert_eq!(copy.line_ending(), LineEnding::CarriageReturnLineFeed);
    assert_eq!(copy.selection(), caret(0));
    assert_eq!(copy.outlining().display_map().row_count(), snapshot.line_count());
    copy.insert_text("x").expect("the copy can be edited by itself");
    assert_ne!(text_of(&copy), text_of(&source), "the two texts are independent from then on");
}

/// Covers FORMAT-002: a caret stays before the same character when white space comes, goes or changes beside it, and in white space that goes away it goes to
/// the nearest place that is left.
#[test]
fn put_formatting_when_white_space_changes_beside_the_caret_should_keep_it_before_the_same_character() {
    let cases = [
        ("before an inserted space", "a¦=1", replacing(1, 1, " "), "a ¦=1"),
        ("before spaces that go away", "a¦  =1", replacing(1, 3, " "), "a¦ =1"),
        ("inside of spaces that go away", "a  ¦  =1", replacing(1, 5, " "), "a ¦=1"),
        ("behind spaces that go away", "a  ¦=1", replacing(1, 3, " "), "a ¦=1"),
        ("before code that goes to another line", "a {¦b", replacing(3, 3, "\n    "), "a {\n    ¦b"),
        ("at the beginning of a line that is indented anew", "a\n¦ b", replacing(2, 3, "    "), "a\n¦    b"),
        ("at the end of the text", "a=1¦", replacing(1, 1, " "), "a =1¦"),
    ];
    for (case, before, edit, after) in cases {
        // Arrange
        let place = |marked: &str| marked.find('¦').expect("the case has its place");
        let mut editor = model(&before.replace('¦', ""));
        editor.set_selection(caret(place(before)));
        let change = editor.text_to_change().change(vec![edit]).expect("the edits are valid");

        // Act
        let step = editor.put_formatting(change, "Format Document");

        // Assert
        assert!(step.is_ok_and(|made| made.is_some()), "{case}");
        assert_eq!((text_of(&editor), editor.selection()), (after.replace('¦', ""), caret(place(after))), "{case}");
    }
}

/// Covers FORMAT-002: a selection keeps the code that it had, without the white space that comes beside it, whichever end the caret is at.
#[test]
fn put_formatting_when_code_is_selected_should_keep_it_selected() {
    for (anchor, head, expected) in [(1, 2, (2, 3)), (2, 1, (3, 2))] {
        // Arrange
        let mut editor = with_carets("a=1", &[(anchor, head)]);
        let change = editor.text_to_change().change(vec![replacing(1, 1, " "), replacing(2, 2, " ")]).expect("the edits are valid");

        // Act
        let step = editor.put_formatting(change, "Format Selection");

        // Assert
        assert!(step.is_ok_and(|made| made.is_some()));
        assert_eq!((text_of(&editor), carets_of(&editor)), ("a = 1".to_owned(), vec![expected]));
    }
}

/// Covers FORMAT-003: formatting is one step with its name, which brings the caret back when it is undone. Without anything to change there is no step.
#[test]
fn put_formatting_when_undone_should_bring_back_the_text_and_the_caret_in_one_step() {
    // Arrange
    let mut editor = model("a=1");
    editor.set_selection(caret(1));
    let prepare = |document: &EditorModel, edits| document.text_to_change().change(edits).expect("the edits are valid");
    let nothing = prepare(&editor, Vec::new());
    let outdated = prepare(&editor, vec![replacing(1, 1, " ")]);

    // Act
    let unchanged = editor.put_formatting(nothing, "Format Document");
    let was_modified = editor.is_modified();
    let change = prepare(&editor, vec![replacing(1, 1, " "), replacing(2, 2, " ")]);
    let formatted = editor.put_formatting(change, "Format Document");
    let names = editor.undo_step_names(0..9);
    let refused = editor.put_formatting(outdated, "Format Document");
    let undone = editor.undo();

    // Assert
    assert_eq!((unchanged, was_modified), (Ok(None), false));
    assert!(formatted.is_ok_and(|made| made.is_some()));
    assert_eq!((names, refused), (vec!["Format Document"], Err(crate::EditorError::ChangeOutdated)));
    assert_eq!((undone, text_of(&editor), editor.selection(), editor.is_modified()), (Ok(true), "a=1".to_owned(), caret(1), false));
}

/// Covers FORMAT-010 and FORMAT-013: the caret that Enter or a paste left on an empty line stands at the indentation that the line needs after formatting, also
/// when nothing had to change.
#[test]
fn put_formatting_when_the_caret_is_on_an_empty_line_should_put_it_at_the_indentation() {
    let break_line: fn(&mut EditorModel) = |editor| editor.insert_newline().expect("the edit applies");
    let paste_line: fn(&mut EditorModel) = |editor| editor.paste(&CopiedText { text: "\n".to_owned(), is_whole_line: false }).expect("the edit applies");
    for (case, edit_text, before) in [("Enter", break_line, 4), ("a paste", paste_line, 0)] {
        for (edits, expected) in [(vec![replacing(6, 6, " ")], "    if (a)\n"), (Vec::new(), "    if(a)\n")] {
            // Arrange
            let mut editor = model("    if(a)");
            editor.set_selection(caret(9));
            edit_text(&mut editor);
            let stood = virtual_heads_of(&editor);
            let change = editor.text_to_change().change(edits).expect("the edits are valid");

            // Act
            let step = editor.put_formatting(change, "Automatic Formatting");

            // Assert
            assert!(step.is_ok(), "{case}");
            assert_eq!((text_of(&editor).as_str(), stood, virtual_heads_of(&editor)), (expected, vec![before], vec![4]), "{case}");
            assert_eq!(editor.selection(), caret(expected.len()), "{case}");
        }
    }
}

/// Covers INVISCHAR-040 and EDITOR-103: a corner of a rectangle past the end of its line stays as far from that when placeholders are switched on and off.
#[test]
fn extend_column_selection_when_a_corner_is_past_the_end_of_a_line_should_keep_it_as_far_from_that() {
    // Arrange: the first line has three columns without placeholders.
    let mut model = EditorModel::new("a\u{200b}b\nabcdefghij", LineEnding::LineFeed, EditorSettings::default());
    model.select_column_rectangle((LineIndex::new(0), 7), (LineIndex::new(1), 2));
    let mut spaces = Vec::new();

    for is_shown in [true, false] {
        // Act
        model.show_invisible_characters(InvisibleCharacters { should_show_zero_width: is_shown, ..InvisibleCharacters::default() });
        model.extend_column_selection(Movement::Right);
        spaces.extend(model.selections().virtual_spaces().next().map(|space| space.anchor));
    }

    // Assert
    assert_eq!(spaces, [4, 4]);
}
