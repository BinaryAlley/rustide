//! Unit tests for [`WidestLine`].

use rustide_text::{ByteOffset, TextBuffer, TextEdit};

use crate::{DisplayMap, widest_line::WidestLine};

/// Covers EDITOR-136 for a long file: its start counts at once, the rest once it was measured, and edits made before that count as well.
#[test]
fn finish_measuring_when_the_text_was_edited_meanwhile_should_go_by_the_edited_text() {
    let short = "int count;\n".repeat(10_000);
    let wide = "x".repeat(500);
    let end = short.len();
    for (case, start, removed, text, early, late) in [
        ("nothing is edited", 0, 0, "", 10, 500),
        ("lines are added before the wide one", 0, 0, "a\nb\n", 10, 500),
        ("the wide line is cut", end + 20, 480, "", 20, 20),
        ("the wide line gets wider", end, 0, "123", 503, 503),
        ("a line is written", 5, 0, "a line of more than ten", 33, 500),
    ] {
        // Arrange
        let mut buffer = TextBuffer::new(&format!("{short}{wide}"));
        let before = buffer.snapshot();
        let display = |counted: &TextBuffer| DisplayMap::new(counted.snapshot().line_count(), []);
        let mut widest = WidestLine::new(&before, 4, &display(&buffer));
        let measuring = widest.measuring().expect("the text is too long to be measured at once");
        let edits = [TextEdit { range: ByteOffset::new(start)..ByteOffset::new(start + removed), text: text.to_owned() }];
        let after = buffer.apply(&edits).expect("the edit is inside the text");

        // Act
        widest.apply_edits(&edits, &before, &after);
        widest.follow_rows(&display(&buffer));
        let known = widest.columns();
        widest.finish_measuring(measuring.measure(), &display(&buffer));

        // Assert
        assert_eq!((known, widest.columns()), (early, late), "{case}");
        assert!(widest.measuring().is_none(), "{case}: it is measured once");
    }
}

#[test]
fn new_when_the_text_is_short_should_measure_it_all_at_once() {
    // Arrange
    let buffer = TextBuffer::new("one\nthree");

    // Act
    let widest = WidestLine::new(&buffer.snapshot(), 4, &DisplayMap::new(2, []));

    // Assert
    assert_eq!((widest.columns(), widest.measuring().is_none()), (5, true));
}
