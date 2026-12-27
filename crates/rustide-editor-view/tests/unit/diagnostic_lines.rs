//! Unit tests for where the wavy lines of diagnostics are.

use std::ops::Range;

use rustide_editor::{EditorModel, EditorSettings, StructureKind, StructureRegion, ZoomLevel};
use rustide_language::{
    Diagnostic, DiagnosticSeverity,
    DiagnosticSeverity::{Error, Message, Warning},
    DocumentDiagnostics,
};
use rustide_text::{ByteOffset, LineEnding, LineIndex};
use rustide_theme::Theme;

use super::{DiagnosticLine, diagnostics_at, lines_in_view};
use crate::{
    editor_frame::{EditorFrame, Viewport},
    editor_geometry::{EditorGeometry, InheritanceMarginPlace},
};

/// Returns an editor with `text` and diagnostics at `places`, whose ids are their numbers.
fn model_with(text: &str, places: &[(usize, usize, DiagnosticSeverity)]) -> EditorModel {
    let mut model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
    let diagnostics = places.iter().enumerate().map(|(number, &(start, end, severity))| Diagnostic {
        range: ByteOffset::new(start)..ByteOffset::new(end),
        severity,
        id: number.to_string().into(),
        message: "Something is wrong.".into(),
        help_address: None,
    });
    model.set_diagnostics(DocumentDiagnostics { diagnostics: diagnostics.collect(), ..DocumentDiagnostics::default() }, model.version());
    model
}

/// Returns the lines of `model` in a view of 100 columns that is scrolled `scroll_left` columns to the right.
fn lines_of(model: &EditorModel, scroll_left: f32) -> Vec<(usize, Range<usize>, DiagnosticSeverity)> {
    let geometry =
        EditorGeometry::new(&Theme::dark().metrics, model.settings(), ZoomLevel::NORMAL, 7.0, model.snapshot().line_count(), InheritanceMarginPlace::Hidden);
    let frame = EditorFrame::build(model, &geometry, Viewport { scroll_top: 0.0, scroll_left, width: 800.0, height: 200.0 });
    let found = model.diagnostics().map_or_default(|found| found.diagnostics.as_slice());
    lines_in_view(found, model, &frame, 100).into_iter().map(|DiagnosticLine { number, columns, severity }| (number, columns, severity)).collect()
}

/// Covers DIAG-022 to DIAG-024 and DIAG-027 where tabs, line breaks of two characters and a scrolled view make a difference.
#[test]
fn lines_in_view_when_columns_are_no_bytes_should_run_under_the_text() {
    let cases = [
        ("behind a tab", "\tab", vec![(0, 3, Error)], 0.0, vec![(1, 4..6, Error)]),
        ("a tab between words", "a\tb", vec![(0, 3, Error)], 0.0, vec![(1, 0..5, Error)]),
        ("empty before a tab at the beginning of a line", "\tb", vec![(0, 0, Error)], 0.0, vec![(1, 0..1, Error)]),
        (
            "empty before a tab inside a warning",
            "a\tb",
            vec![(0, 3, Warning), (1, 1, Error)],
            0.0,
            vec![(1, 0..1, Warning), (1, 1..2, Error), (1, 2..5, Warning)],
        ),
        ("empty before a character", "ab;c", vec![(2, 2, Error)], 0.0, vec![(1, 2..3, Error)]),
        ("empty behind the last character", "ab\nc", vec![(2, 2, Error)], 0.0, vec![(1, 2..3, Error)]),
        ("empty behind a tab at the end of a line", "a\t\nc", vec![(2, 2, Error)], 0.0, vec![(1, 4..5, Error)]),
        ("empty behind a word with a warning", "ab\nc", vec![(0, 2, Warning), (2, 2, Error)], 0.0, vec![(1, 0..2, Warning), (1, 2..3, Error)]),
        ("empty behind a line that ends right before the view", "ab\nabcdef", vec![(2, 2, Error)], 2.0, vec![(1, 2..3, Error)]),
        ("empty behind a line that ends left of the view", "ab\nabcdef", vec![(2, 2, Error)], 3.0, vec![]),
        ("empty behind a space", "a ", vec![(2, 2, Error)], 0.0, vec![(1, 1..2, Error)]),
        ("white space at the beginning of a line", "  ab", vec![(0, 2, Error)], 0.0, vec![(1, 0..1, Error)]),
        ("a line of white space", "  \na", vec![(0, 3, Error)], 0.0, vec![(1, 0..1, Error)]),
        ("a line break of two characters", "ab\r\nc", vec![(2, 4, Error)], 0.0, vec![(1, 2..3, Error)]),
        ("the end of a text that ends with a line break", "ab\n", vec![(3, 3, Error)], 0.0, vec![(1, 2..3, Error)]),
        ("two on an empty line", "\na", vec![(0, 0, Message), (0, 0, Warning)], 0.0, vec![(1, 0..1, Warning)]),
        ("an empty line left of the view", "\nabcdef", vec![(0, 0, Error)], 2.0, vec![]),
        ("begun left of the view", "abcdef", vec![(0, 4, Error), (0, 5, Message)], 2.0, vec![(1, 2..4, Error), (1, 4..5, Message)]),
        ("beside each other", "abcd", vec![(0, 2, Error), (2, 4, Error)], 0.0, vec![(1, 0..4, Error)]),
    ];
    for (case, text, places, scroll_left, expected) in cases {
        // Act
        let lines = lines_of(&model_with(text, &places), scroll_left);

        // Assert
        assert_eq!(lines, expected, "case: {case}");
    }
}

/// Covers DIAG-025: what a collapsed region hides has no line, and the text of its first line that is still there keeps its own.
#[test]
fn lines_in_view_when_a_region_is_collapsed_should_leave_out_what_it_hides() {
    // Arrange
    let text = "void Go() {\n  one;\n  two;\n}\nlast\n";
    let last = text.find("last").expect("the text has it");
    let mut model = model_with(text, &[(5, 7, Warning), (10, 18, Error), (17, 17, Error), (21, 24, Error), (last, last + 4, Error)]);
    let at = ByteOffset::new;
    let region = StructureRegion { header: at(0), start: at(0), open: at(10), close: at(26), kind: StructureKind::Block };
    model.set_regions(vec![region], model.version());
    assert_eq!(lines_of(&model, 0.0).len(), 5, "without collapsing, each line has its own");

    // Act
    let is_collapsed = model.toggle_outlining_at_line(LineIndex::new(0));

    // Assert
    assert!(is_collapsed, "the region collapses");
    assert_eq!(lines_of(&model, 0.0), [(1, 5..7, Warning), (1, 10..11, Error), (5, 0..4, Error)]);
}

/// Covers DIAG-025: a directive that names a collapsed region gives its line to that name, so nothing is underlined there.
#[test]
fn lines_in_view_when_the_name_of_a_region_is_shown_should_have_no_line_under_it() {
    // Arrange
    let text = "#region One\na\n#endregion\nlast\n";
    let mut model = model_with(text, &[(0, 7, Warning), (12, 13, Error), (25, 29, Error)]);
    let at = ByteOffset::new;
    let region = StructureRegion { header: at(0), start: at(0), open: at(0), close: at(14), kind: StructureKind::Directive };
    model.set_regions(vec![region], model.version());

    // Act
    let is_collapsed = model.toggle_outlining_at_line(LineIndex::new(0));

    // Assert
    assert!(is_collapsed, "the region collapses");
    assert_eq!(lines_of(&model, 0.0), [(4, 0..4, Error)]);
}

/// Covers DIAG-030 and DIAG-033: exactly the text over a line reaches the diagnostics, the worst first; at the caret also the place behind it.
#[test]
fn diagnostics_at_when_lines_overlap_should_tell_the_worst_first() {
    // Arrange
    let model = model_with("abc def\n\nx", &[(0, 7, Message), (1, 3, Error), (2, 5, Warning), (7, 7, Error), (8, 8, Warning)]);
    let cases = [
        ("the first character", 0, false, vec!["0"]),
        ("under all three", 2, false, vec!["1", "2", "0"]),
        ("on a space inside", 3, false, vec!["2", "0"]),
        ("behind the error, for the caret", 3, true, vec!["1", "2", "0"]),
        ("the last character", 6, false, vec!["0"]),
        ("the cell behind the last character, where the empty place is", 7, false, vec!["3"]),
        ("behind the last character, for the caret", 7, true, vec!["3", "0"]),
        ("on the empty line", 8, false, vec!["4"]),
        ("on a line without any", 9, false, vec![]),
    ];
    for (case, offset, is_end_included, expected) in cases {
        // Act
        let there = diagnostics_at(&model, ByteOffset::new(offset), is_end_included);

        // Assert
        let ids: Vec<&str> = there.iter().map(|diagnostic| &*diagnostic.id).collect();
        assert_eq!(ids, expected, "case: {case}");
    }
}
