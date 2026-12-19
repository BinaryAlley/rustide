//! Unit tests for [`LineCursor`].

use rustide_workspace::SourcePosition;

use crate::line_cursor::LineCursor;

/// Covers FINDFILES-033: the lines of the editor, also where an offset lies in a line break or behind the last one.
#[test]
fn position_of_when_lines_end_in_every_way_should_count_lines_and_utf16_units() {
    // Arrange
    let text = "a\r\n\u{1d11e}b\rc\n";
    let cases = [
        ("the start", 0, 1, 1),
        ("inside CRLF", 2, 1, 2),
        ("the second line", 3, 2, 1),
        ("behind a wide character", 7, 2, 3),
        ("the third line", 9, 3, 1),
        ("the end", 11, 4, 1),
    ];

    for (case, offset, line, column) in cases {
        let mut cursor = LineCursor::new(text);

        // Act
        cursor.advance_to(offset);

        // Assert
        assert_eq!(cursor.position_of(offset), SourcePosition { line, column: Some(column) }, "{case}");
    }
}

#[test]
fn advance_to_when_the_offset_is_behind_the_text_should_stay_in_the_last_line() {
    // Arrange
    let mut cursor = LineCursor::new("one\ntwo");

    // Act
    cursor.advance_to(100);

    // Assert
    assert_eq!((cursor.number(), cursor.start(), cursor.line()), (2, 4, "two"));
    assert_eq!(cursor.position_of(100), SourcePosition { line: 2, column: Some(4) });
}
