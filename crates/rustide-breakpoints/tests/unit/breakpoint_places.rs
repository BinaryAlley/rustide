//! Unit tests for [`place_on_line`].

use std::ops::Range;

use rustide_text::{ByteOffset, LineIndex, TextSnapshot, TextVersion};

use super::place_on_line;

/// A method with two statements in a line, a statement over three lines and lines without code.
const TEXT: &str = "void Add()\n{\n    a(); b();\n\n    Sum(\n        c,\n        d);\n    // done\n}\n\n";

/// Returns the places of [`TEXT`].
fn places() -> Vec<Range<ByteOffset>> {
    let place = |said: &str| {
        let start = TEXT.find(said).unwrap_or_default();
        ByteOffset::new(start)..ByteOffset::new(start + said.len())
    };
    vec![place("{"), place("a();"), place("b();"), place("Sum(\n        c,\n        d);"), place("}")]
}

/// Returns the first line of the place for a breakpoint on `line`, counted from one, with the caret at the text `caret`.
fn found(line: usize, caret: Option<&str>) -> Option<String> {
    let text = TextSnapshot::new(TEXT, TextVersion::default());
    let offset = caret.and_then(|said| TEXT.find(said)).map(ByteOffset::new);
    let place = place_on_line(&places(), &text, LineIndex::new(line - 1), offset)?;
    text.text_in(place).ok().map(|said| said.lines().next().unwrap_or_default().to_owned())
}

/// Covers BREAKPOINT-003 and BREAKPOINT-016: the first statement that begins on the line, the one that goes on there, or the next one below.
#[test]
fn place_on_line_when_called_for_each_line_should_return_its_statement() {
    for (line, expected) in [(1, "{"), (2, "{"), (3, "a();"), (4, "Sum("), (5, "Sum("), (6, "Sum("), (7, "Sum("), (8, "}"), (9, "}")] {
        // Act
        let place = found(line, None);

        // Assert
        assert_eq!(place.as_deref(), Some(expected), "line: {line}");
    }
}

/// Covers BREAKPOINT-002: with the caret in one of several statements of a line it is that one.
#[test]
fn place_on_line_when_the_caret_is_in_a_statement_should_return_that_one() {
    for (caret, expected) in [("a();", "a();"), ("b();", "b();"), ("();\n\n", "b();"), ("    a();", "a();")] {
        // Act
        let place = found(3, Some(caret));

        // Assert
        assert_eq!(place.as_deref(), Some(expected), "caret: {caret:?}");
    }
}

/// Covers BREAKPOINT-003: it goes nowhere when there is no statement at the line or below it.
#[test]
fn place_on_line_when_nothing_is_left_should_return_none() {
    for line in [10, 11, 12, 500] {
        // Act
        let place = found(line, None);

        // Assert
        assert_eq!(place, None, "line: {line}");
    }
}
