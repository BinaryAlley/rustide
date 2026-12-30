//! Unit tests for [`MarkedLines`].

use rustide_text::{LineIndex, TextSnapshot, TextVersion};

use crate::{
    coverage_line::{CoverageLine, LineKind, MemberLine, lines_of_members},
    marked_lines::MarkedLines,
};

/// The text that was tested.
const TESTED: &str = "class Cart\n{\n    first();\n    second();\n}\n";

/// Returns what was measured of the lines 3, which ran, and 4, which did not.
fn measured() -> Vec<CoverageLine> {
    lines_of_members([(3, 1), (4, 0)].map(|(line, hits)| MemberLine { line, hits, covered_branches: 0, branches: 0 }).to_vec())
}

/// Returns the lines that are marked in `text`, counted from zero, each with its kind.
fn marked(text: &str) -> Vec<(usize, LineKind)> {
    let tested = TextSnapshot::new(TESTED, TextVersion::new(1));
    let current = TextSnapshot::new(text, TextVersion::new(2));
    let marked = MarkedLines::new(&measured(), &tested, &current);
    marked.lines().iter().map(|(line, known)| (line.get(), known.kind())).collect()
}

/// Covers COVERAGE-040: the marks move with their lines, a changed line loses its mark, and has it again when the change is undone.
#[test]
fn new_when_the_text_was_edited_should_mark_the_lines_that_kept_their_text() {
    // Act
    let unchanged = marked(TESTED);
    let moved = marked(&format!("// new\n{TESTED}"));
    let changed = marked(&TESTED.replace("first()", "other()"));

    // Assert
    assert_eq!(unchanged, [(2, LineKind::Covered), (3, LineKind::Uncovered)]);
    assert_eq!(moved, [(3, LineKind::Covered), (4, LineKind::Uncovered)]);
    assert_eq!(changed, [(3, LineKind::Uncovered)]);
}

/// Covers COVERAGE-012: a line is only known in the version that it was found in, and one that the text does not have is not marked.
#[test]
fn line_when_the_version_is_another_one_should_know_nothing() {
    // Arrange
    let text = TextSnapshot::new("one line", TextVersion::new(1));
    let tested = TextSnapshot::new(TESTED, TextVersion::new(1));

    // Act
    let (short, whole) = (MarkedLines::new(&measured(), &text, &text), MarkedLines::new(&measured(), &tested, &tested));

    // Assert
    assert!(short.lines().is_empty());
    assert!(whole.line(LineIndex::new(2), TextVersion::new(1)).is_some());
    assert!(whole.line(LineIndex::new(2), TextVersion::new(2)).is_none());
}
