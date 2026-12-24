//! Unit tests for [`Breakpoint`].

use std::{ops::Range, path::PathBuf};

use crate::{Breakpoint, DocumentEdit, SourcePosition};

/// Returns the position at `line` and `column`.
fn at(line: u32, column: u32) -> SourcePosition {
    SourcePosition { line, column: Some(column) }
}

/// Returns the edit that puts text which ends at `new_end` in the place of `replaced`.
fn edit(replaced: Range<SourcePosition>, new_end: SourcePosition) -> DocumentEdit {
    DocumentEdit { replaced, new_end }
}

/// Returns a breakpoint at the statement from column 9 to column 20 of line 5.
fn breakpoint() -> Breakpoint {
    Breakpoint { path: PathBuf::from("Cart.cs"), statement: at(5, 9)..at(5, 20), is_enabled: true }
}

/// Covers BREAKPOINT-004 and BREAKPOINT-018.
#[test]
fn statement_after_when_text_changes_should_keep_to_the_statement() {
    // Arrange
    let cases = [
        ("a line is put in above", edit(at(2, 1)..at(2, 1), at(3, 1)), Some(at(6, 9)..at(6, 20))),
        ("a line above is deleted", edit(at(2, 1)..at(3, 1), at(2, 1)), Some(at(4, 9)..at(4, 20))),
        ("a line is broken right before it", edit(at(5, 9)..at(5, 9), at(6, 9)), Some(at(6, 9)..at(6, 20))),
        ("text is typed inside", edit(at(5, 12)..at(5, 12), at(5, 15)), Some(at(5, 9)..at(5, 23))),
        ("a line is broken inside", edit(at(5, 12)..at(5, 12), at(6, 5)), Some(at(5, 9)..at(6, 13))),
        ("its first letters are replaced", edit(at(5, 9)..at(5, 12), at(5, 10)), Some(at(5, 9)..at(5, 18))),
        ("its last letters are replaced", edit(at(5, 18)..at(5, 20), at(5, 30)), Some(at(5, 9)..at(5, 30))),
        ("text is typed right behind", edit(at(5, 20)..at(5, 20), at(5, 25)), Some(at(5, 9)..at(5, 20))),
        ("text changes below", edit(at(7, 1)..at(8, 1), at(7, 1)), Some(at(5, 9)..at(5, 20))),
        ("it is replaced", edit(at(5, 9)..at(5, 20), at(5, 14)), Some(at(5, 9)..at(5, 14))),
        ("it is deleted", edit(at(5, 9)..at(5, 20), at(5, 9)), None),
        ("its line is deleted", edit(at(5, 1)..at(6, 1), at(5, 1)), None),
        ("the whole text is read again", edit(at(1, 1)..at(90, 1), at(80, 1)), Some(at(5, 9)..at(5, 20))),
        ("the whole text becomes shorter than its place", edit(at(1, 1)..at(90, 1), at(3, 1)), None),
        ("the start is cut off with what is above", edit(at(4, 3)..at(5, 12), at(4, 3)), Some(at(4, 3)..at(4, 11))),
        ("the end is cut off with what is below", edit(at(5, 15)..at(7, 4), at(5, 15)), Some(at(5, 9)..at(5, 15))),
    ];

    for (name, change, expected) in cases {
        // Act
        let statement = breakpoint().statement_after(&change);

        // Assert
        assert_eq!(statement, expected, "case: {name}");
    }
}

#[test]
fn line_and_column_when_called_should_be_those_of_the_start() {
    // Arrange
    let breakpoint = breakpoint();

    // Act
    let place = (breakpoint.line(), breakpoint.column());

    // Assert
    assert_eq!(place, (5, 9));
}
