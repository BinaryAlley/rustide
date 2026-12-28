//! Unit tests for [`DiagnosticsMap`](super::DiagnosticsMap), through the editor model that owns it.

use std::ops::Range;

use rustide_language::{Diagnostic, DiagnosticSeverity, DocumentDiagnostics};
use rustide_text::{ByteOffset, LineEnding, TextEdit};

use crate::{EditorModel, EditorSettings};

/// A text whose words are the places of these tests.
const TEXT: &str = "one two three four";

/// Edits of one step, in the text before them.
type Edits<'text> = Vec<(Range<usize>, &'text str)>;

/// The name of a case, its edits, and where the diagnostics are after them.
type EditCase<'text> = (&'text str, Edits<'text>, Vec<(usize, usize)>);

/// Returns an editor with [`TEXT`] and warnings at `places`.
fn model_with(places: &[(usize, usize)]) -> EditorModel {
    let mut model = EditorModel::new(TEXT, LineEnding::LineFeed, EditorSettings::default());
    model.set_diagnostics(found_at(places), model.version());
    model
}

/// Returns the bytes `range`.
fn bytes(range: Range<usize>) -> Range<ByteOffset> {
    ByteOffset::new(range.start)..ByteOffset::new(range.end)
}

/// Returns a diagnostic at `place`.
fn diagnostic((start, end): (usize, usize), severity: DiagnosticSeverity, id: &str) -> Diagnostic {
    Diagnostic { range: bytes(start..end), severity, id: id.into(), message: "Something is wrong.".into(), help_address: None }
}

/// Returns warnings at `places`.
fn found_at(places: &[(usize, usize)]) -> DocumentDiagnostics {
    let diagnostics = places.iter().map(|&place| diagnostic(place, DiagnosticSeverity::Warning, "T1")).collect();
    DocumentDiagnostics { diagnostics, ..DocumentDiagnostics::default() }
}

/// Returns where the diagnostics of `model` are.
fn places(model: &EditorModel) -> Vec<(usize, usize)> {
    let found = model.diagnostics().expect("the diagnostics were set");
    found.diagnostics.iter().map(|diagnostic| (diagnostic.range.start.get(), diagnostic.range.end.get())).collect()
}

/// Makes `edits` in one step.
fn change(model: &mut EditorModel, edits: Edits<'_>) {
    let edits = edits.into_iter().map(|(range, text)| TextEdit::new(bytes(range), text));
    model.change_text(edits.collect(), "Test").expect("the edits fit the text");
}

/// Covers DIAG-036 and DIAG-041: nothing is known before the first answer, which is then kept in the order of the diagnostics with all that it says.
#[test]
fn set_diagnostics_when_they_are_out_of_order_should_keep_all_in_order() {
    // Arrange
    let mut model = EditorModel::new(TEXT, LineEnding::LineFeed, EditorSettings::default());
    assert_eq!(model.diagnostics(), None);
    let ordered = [
        diagnostic((0, 7), DiagnosticSeverity::Message, "T9"),
        diagnostic((0, 3), DiagnosticSeverity::Error, "T5"),
        diagnostic((0, 3), DiagnosticSeverity::Warning, "T1"),
        diagnostic((0, 3), DiagnosticSeverity::Warning, "T2"),
        diagnostic((8, 8), DiagnosticSeverity::Error, "T1"),
    ];
    let mut diagnostics = ordered.to_vec();
    diagnostics.reverse();

    // Act
    model.set_diagnostics(DocumentDiagnostics { diagnostics, omitted_count: 7, is_syntax_only: true }, model.version());

    // Assert
    assert_eq!(model.diagnostics(), Some(&DocumentDiagnostics { diagnostics: ordered.to_vec(), omitted_count: 7, is_syntax_only: true }));
}

/// Covers DIAG-020: what is left of a place keeps its diagnostic, and text typed inside belongs to it, but not text typed at its ends.
#[test]
fn change_text_when_a_place_is_edited_should_keep_what_is_left_of_it() {
    let cases: [EditCase<'_>; 14] = [
        ("before it", vec![(0..0, "ab")], vec![(6, 9)]),
        ("directly before it", vec![(4..4, "ab")], vec![(6, 9)]),
        ("inside it", vec![(5..5, "ab")], vec![(4, 9)]),
        ("directly behind it", vec![(7..7, "ab")], vec![(4, 7)]),
        ("behind it", vec![(9..10, "")], vec![(4, 7)]),
        ("a deletion that ends right before it", vec![(3..4, "")], vec![(3, 6)]),
        ("over its beginning", vec![(2..5, "xyz")], vec![(5, 7)]),
        ("over its first character only", vec![(4..5, "xyz")], vec![(7, 9)]),
        ("over its end", vec![(6..9, "xyz")], vec![(4, 6)]),
        ("over its middle", vec![(5..6, "xyz")], vec![(4, 9)]),
        ("over all of it", vec![(4..7, "xyz")], vec![]),
        ("over more than it", vec![(2..9, "")], vec![]),
        ("over its two halves in one step", vec![(4..5, ""), (5..7, "x")], vec![]),
        ("at several places in one step", vec![(0..1, ""), (5..5, "ab"), (6..8, ""), (9..9, "z")], vec![(3, 7)]),
    ];
    for (case, edits, expected) in cases {
        // Arrange
        let mut model = model_with(&[(4, 7)]);

        // Act
        change(&mut model, edits);

        // Assert
        assert_eq!(places(&model), expected, "case: {case}");
    }
}

/// Covers DIAG-020: an empty place moves behind text typed at it, and goes only with the text on both of its sides.
#[test]
fn change_text_when_a_place_is_empty_should_remove_it_only_with_both_its_sides() {
    let cases: [EditCase<'_>; 11] = [
        ("text before it", vec![(0..0, "ab")], vec![(9, 9)]),
        ("text at it", vec![(7..7, "ab")], vec![(9, 9)]),
        ("text behind it", vec![(8..8, "ab")], vec![(7, 7)]),
        ("text before it is deleted", vec![(5..7, "")], vec![(5, 5)]),
        ("text before it is replaced", vec![(5..7, "xyz")], vec![(8, 8)]),
        ("text behind it is deleted", vec![(7..9, "")], vec![(7, 7)]),
        ("text on both sides is deleted", vec![(6..8, "")], vec![]),
        ("text on both sides is replaced", vec![(6..8, "ab")], vec![]),
        ("both sides are deleted for themselves", vec![(6..7, ""), (7..8, "")], vec![]),
        ("both sides are deleted around text typed at it", vec![(6..7, ""), (7..7, "ab"), (7..8, "")], vec![]),
        ("text at it and more behind it", vec![(7..7, "ab"), (8..8, "c")], vec![(9, 9)]),
    ];
    for (case, edits, expected) in cases {
        // Arrange
        let mut model = model_with(&[(7, 7)]);

        // Act
        change(&mut model, edits);

        // Assert
        assert_eq!(places(&model), expected, "case: {case}");
    }
}

/// Covers DIAG-020: white space typed at an empty place is not the text that something is missing behind, so the place stays before it.
#[test]
fn change_text_when_white_space_is_typed_at_an_empty_place_should_leave_it_there() {
    let cases: [EditCase<'_>; 9] = [
        ("a space", vec![(7..7, " ")], vec![(7, 7)]),
        ("a line break with an indentation", vec![(7..7, "\r\n\t  ")], vec![(7, 7)]),
        ("a wide space", vec![(7..7, "\u{3000}")], vec![(7, 7)]),
        ("text with white space behind it", vec![(7..7, " \u{e9} \n")], vec![(10, 10)]),
        ("text and white space in two edits", vec![(7..7, "ab "), (7..7, "\n")], vec![(9, 9)]),
        ("white space and text in two edits", vec![(7..7, "\n"), (7..7, "ab")], vec![(10, 10)]),
        ("text before it too", vec![(0..0, "ab"), (7..7, "\n")], vec![(9, 9)]),
        ("text behind it is deleted too", vec![(7..7, "\n"), (7..8, "")], vec![(7, 7)]),
        ("text before it is deleted too", vec![(5..7, ""), (7..7, "\n")], vec![(5, 5)]),
    ];
    for (case, edits, expected) in cases {
        // Arrange
        let mut model = model_with(&[(7, 7)]);

        // Act
        change(&mut model, edits);

        // Assert
        assert_eq!(places(&model), expected, "case: {case}");
    }
}

/// Covers DIAG-027: what is missing at the end of the file is missing behind its last text; any other place stays.
#[test]
fn set_diagnostics_when_a_place_is_empty_at_the_end_should_put_it_behind_the_last_text() {
    let cases = [
        ("empty lines behind the text", "a {\n\n", (5, 5), (3, 3)),
        ("spaces and line breaks of two characters", "\u{e9} \t\r\n ", (7, 7), (2, 2)),
        ("directly behind the text", "ab", (2, 2), (2, 2)),
        ("no text at all", " \n", (2, 2), (2, 2)),
        ("an empty file", "", (0, 0), (0, 0)),
        ("text behind it", "a\n\nb", (2, 2), (2, 2)),
        ("an empty line behind it", "a\n\n", (2, 2), (2, 2)),
        ("not empty", "a\n\n", (1, 3), (1, 3)),
    ];
    for (case, text, place, expected) in cases {
        // Arrange
        let mut model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());

        // Act
        model.set_diagnostics(found_at(&[place]), model.version());

        // Assert
        assert_eq!(places(&model), [expected], "case: {case}");
    }
}

/// Covers DIAG-027: line breaks typed at the end leave the place at the last text, and text typed there takes it along.
#[test]
fn change_text_when_the_end_of_the_file_is_edited_should_keep_the_place_behind_the_last_text() {
    let cases: [EditCase<'_>; 3] = [
        ("a line break", vec![(18..18, "\n")], vec![(18, 18)]),
        ("text", vec![(18..18, " x")], vec![(20, 20)]),
        ("the last word is deleted", vec![(14..18, "")], vec![(13, 13)]),
    ];
    for (case, edits, expected) in cases {
        // Arrange
        let mut model = model_with(&[(18, 18)]);

        // Act
        change(&mut model, edits);

        // Assert
        assert_eq!(places(&model), expected, "case: {case}");
    }
}

/// Covers DIAG-020 and DIAG-041: places inside each other each follow the edits, and stay in their order when they begin at the same character afterwards.
#[test]
fn change_text_when_places_lie_in_each_other_should_move_each_and_keep_the_order() {
    // Arrange
    let mut model = model_with(&[(0, 13), (4, 7), (5, 13), (14, 18)]);

    // Act
    change(&mut model, vec![(4..6, "")]);

    // Assert
    assert_eq!(places(&model), [(0, 11), (4, 11), (4, 5), (12, 16)]);
}

/// Covers DIAG-021: an answer for an older text is moved to the current one, and never takes the place of a newer one.
#[test]
fn set_diagnostics_when_the_text_has_changed_since_should_move_them_but_keep_newer_ones() {
    // Arrange
    let mut model = model_with(&[]);
    let old = model.version();
    change(&mut model, vec![(3..3, "s"), (10..11, "")]);

    // Act
    model.set_diagnostics(found_at(&[(0, 3), (4, 7), (8, 13), (14, 18)]), old);

    // Assert
    assert_eq!(places(&model), [(0, 3), (5, 8), (9, 13), (14, 18)]);
    model.set_diagnostics(found_at(&[(0, 1)]), model.version());
    model.set_diagnostics(found_at(&[(4, 7)]), old);
    assert_eq!(places(&model), [(0, 1)], "an older answer took the place of a newer one");
}

/// Covers DIAG-043: a place behind the end of the text is left out.
#[test]
fn set_diagnostics_when_a_place_ends_past_the_text_should_leave_it_out() {
    let model = model_with(&[(0, 3), (14, 19), (18, 18), (40, 40)]);

    assert_eq!(places(&model), [(0, 3), (18, 18)]);
}

/// Covers DIAG-021: Undo is an edit like any other, so what was moved goes back and what was deleted stays away.
#[test]
fn undo_when_a_change_moved_and_removed_diagnostics_should_only_move_them_back() {
    // Arrange
    let mut model = model_with(&[(4, 7), (14, 18)]);
    change(&mut model, vec![(3..7, "")]);
    assert_eq!(places(&model), [(10, 14)]);

    // Act
    model.undo().expect("the text can be edited");

    // Assert
    assert_eq!(places(&model), [(14, 18)]);
}

/// Covers DIAG-050: what is handed to the Error List is what the document has, and nothing before the first answer.
#[test]
fn shared_diagnostics_when_the_document_has_diagnostics_should_return_the_same() {
    // Arrange
    let mut model = EditorModel::new(TEXT, LineEnding::LineFeed, EditorSettings::default());
    assert_eq!(model.shared_diagnostics(), None);
    model.set_diagnostics(found_at(&[(2, 4)]), model.version());

    // Act
    let shared = model.shared_diagnostics();

    // Assert
    assert_eq!(shared.as_deref(), model.diagnostics());
}
