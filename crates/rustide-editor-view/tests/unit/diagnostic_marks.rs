//! Unit tests for [`DiagnosticMarks`]: where errors, warnings and messages are in the vertical scroll bar (DIAG-060).

use std::{ops::Range, rc::Rc};

use rustide_editor::{BraceStructureProvider, EditorModel, EditorSettings, StructureProvider as _};
use rustide_language::{Diagnostic, DiagnosticSeverity, DocumentDiagnostics};
use rustide_text::{ByteOffset, LineEnding, LineIndex, TextEdit};

use super::{DiagnosticMark, DiagnosticMarks};
use crate::{change_tracking::ScrollBarLayout, editor_geometry::mark_top};

/// A scroll bar of a text of 101 rows.
const LAYOUT: ScrollBarLayout = ScrollBarLayout { rows: 101, visible: 20, track: 300.0, minimum: 6.0 };

/// Returns a diagnostic of `severity` at the bytes `place`.
fn diagnostic(severity: DiagnosticSeverity, place: Range<usize>) -> Diagnostic {
    Diagnostic {
        range: ByteOffset::new(place.start)..ByteOffset::new(place.end),
        id: "CS0103".into(),
        severity,
        message: "This is wrong.".into(),
        help_address: None,
    }
}

/// Returns a model of `text` in which `diagnostics` were found.
fn model_with(text: &str, diagnostics: Vec<Diagnostic>) -> EditorModel {
    let mut model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
    let found = DocumentDiagnostics { diagnostics, omitted_count: 0, is_syntax_only: false };
    model.set_diagnostics(found, model.version());
    model
}

/// Returns the mark of `severity` over the rows `first` to `last`, counted from 0.
fn mark(severity: DiagnosticSeverity, first: f32, last: f32) -> DiagnosticMark {
    let top_of = |row: f32| mark_top(row, LAYOUT.rows, LAYOUT.visible, LAYOUT.track, LAYOUT.minimum);
    DiagnosticMark { severity, top: top_of(first), height: top_of(last) - top_of(first) + LAYOUT.minimum }
}

/// Covers DIAG-060: each line with a diagnostic has a mark at the place that matches the line, and that of the worst is painted over the others.
#[test]
fn of_when_lines_have_diagnostics_should_mark_each_with_the_worst_last() {
    // Arrange
    let (error, warning, message) = (DiagnosticSeverity::Error, DiagnosticSeverity::Warning, DiagnosticSeverity::Message);
    let found = vec![diagnostic(error, 20..21), diagnostic(message, 20..21), diagnostic(warning, 100..101), diagnostic(error, 200..200)];
    let model = model_with(&"x\n".repeat(100), found);

    // Act
    let marks = DiagnosticMarks::default().of(&model, LAYOUT);

    // Assert
    assert_eq!(*marks, [mark(message, 10.0, 10.0), mark(warning, 50.0, 50.0), mark(error, 10.0, 10.0), mark(error, 99.0, 99.0)]);
}

/// Covers DIAG-060: one over several lines marks them all, without the line behind the line break at its end.
#[test]
fn of_when_a_diagnostic_is_over_several_lines_should_mark_all_of_them() {
    // Arrange
    let model = model_with(&"x\n".repeat(100), vec![diagnostic(DiagnosticSeverity::Error, 20..26)]);

    // Act
    let marks = DiagnosticMarks::default().of(&model, LAYOUT);

    // Assert
    assert_eq!(*marks, [mark(DiagnosticSeverity::Error, 10.0, 12.0)]);
}

/// Covers DIAG-060: the marks are found again only when diagnostics, lines, collapsed regions or the bar have changed.
#[test]
fn of_when_nothing_has_changed_should_return_the_marks_of_before() {
    // Arrange
    let mut model = model_with("class C\n{\n    a;\n    b;\n}\nx\n", vec![diagnostic(DiagnosticSeverity::Error, 26..27)]);
    let snapshot = model.snapshot();
    model.set_regions(BraceStructureProvider.regions(&snapshot), snapshot.version());
    let marks = DiagnosticMarks::default();
    let layout = ScrollBarLayout { rows: 7, ..LAYOUT };

    // Act
    let first = marks.of(&model, layout);
    let again = marks.of(&model, layout);
    let lower = marks.of(&model, ScrollBarLayout { track: 100.0, ..layout });
    let before_the_edit = marks.of(&model, layout);
    model.change_text(vec![TextEdit::new(ByteOffset::new(0)..ByteOffset::new(0), "\n")], "Test").expect("the edit fits");
    let after_the_edit = marks.of(&model, layout);
    assert!(model.toggle_outlining_at_line(LineIndex::new(1)), "the class collapses");
    let collapsed = marks.of(&model, layout);

    // Assert
    assert!(Rc::ptr_eq(&first, &again), "the marks were found again although nothing has changed");
    assert_ne!(lower, first, "the height of the bar");
    let tops: Vec<f32> = [&before_the_edit, &after_the_edit, &collapsed].iter().filter_map(|marks| Some(marks.first()?.top)).collect();
    assert!(tops.len() == 3 && tops[0] < tops[1] && tops[2] < tops[0], "a line break moves the mark down, a collapsed region up: {tops:?}");
}

/// Covers DIAG-036 and DIAG-060: before the first answer, and when nothing is wrong, there is no mark.
#[test]
fn of_when_nothing_is_known_to_be_wrong_should_be_empty() {
    // Arrange
    let unknown = EditorModel::new("x\n", LineEnding::LineFeed, EditorSettings::default());
    let right = model_with("x\n", Vec::new());

    for (case, model) in [("no answer yet", unknown), ("nothing is wrong", right)] {
        // Act
        let marks = DiagnosticMarks::default().of(&model, LAYOUT);

        // Assert
        assert_eq!(*marks, [], "case: {case}");
    }
}
