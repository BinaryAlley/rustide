//! Unit tests for [`TextBuffer`].

use proptest::prelude::*;

use crate::{Bias, ByteOffset, LineIndex, TextBuffer, TextEdit, TextError, TextVersion};

#[test]
fn apply_when_edits_are_in_order_should_make_the_next_version_with_every_edit() {
    // Arrange
    let mut buffer = TextBuffer::new("hello world");
    let edits = [
        TextEdit::new(ByteOffset::new(0)..ByteOffset::new(5), "goodbye"),
        TextEdit::insert(ByteOffset::new(11), "!"),
        TextEdit::delete(ByteOffset::new(5)..ByteOffset::new(6)),
    ];
    let mut sorted = edits.to_vec();
    sorted.sort_by_key(|edit| edit.range.start);

    // Act
    let snapshot = buffer.apply(&sorted).expect("the edits are valid");

    // Assert
    assert_eq!(snapshot.to_text(), "goodbyeworld!");
    assert_eq!(snapshot.version(), TextVersion::new(1));
    assert_eq!(buffer.version(), TextVersion::new(1));
}

#[test]
fn apply_when_there_are_no_edits_should_keep_the_version() {
    // Arrange
    let mut buffer = TextBuffer::new("text");

    // Act
    let snapshot = buffer.apply(&[]).expect("no edits are valid");

    // Assert
    assert_eq!(snapshot.version(), TextVersion::default());
}

#[test]
fn apply_when_edits_are_wrong_should_fail_and_leave_the_buffer_unchanged() {
    // Arrange
    let mut buffer = TextBuffer::new("a\u{e9}cdef");
    let cases = [
        (vec![TextEdit::insert(ByteOffset::new(2), "x")], TextError::NotCharacterBoundary { offset: ByteOffset::new(2) }),
        (vec![TextEdit::insert(ByteOffset::new(40), "x")], TextError::OutOfBounds { end: ByteOffset::new(40), length: ByteOffset::new(7) }),
        (
            vec![TextEdit::delete(ByteOffset::new(3)..ByteOffset::new(5)), TextEdit::delete(ByteOffset::new(4)..ByteOffset::new(6))],
            TextError::OverlappingEdits { offset: ByteOffset::new(4) },
        ),
        (
            vec![TextEdit::insert(ByteOffset::new(5), "x"), TextEdit::insert(ByteOffset::new(3), "y")],
            TextError::OverlappingEdits { offset: ByteOffset::new(3) },
        ),
    ];

    for (edits, expected) in cases {
        // Act
        let result = buffer.apply(&edits);

        // Assert
        assert_eq!(result, Err(expected));
        assert_eq!((buffer.version(), buffer.snapshot().to_text()), (TextVersion::default(), "a\u{e9}cdef".to_owned()));
    }
}

#[test]
fn map_offset_when_text_changed_around_it_should_follow_the_text() {
    // Arrange
    let mut buffer = TextBuffer::new("0123456789");
    let first = buffer.version();
    buffer.apply(&[TextEdit::insert(ByteOffset::new(2), "ab"), TextEdit::new(ByteOffset::new(5)..ByteOffset::new(7), "X")]).expect("valid edits");
    let second = buffer.version();
    buffer.apply(&[TextEdit::delete(ByteOffset::new(0)..ByteOffset::new(1))]).expect("a valid edit");
    let cases = [
        (first, 1, Bias::Left, 0),
        (first, 2, Bias::Left, 1),
        (first, 2, Bias::Right, 3),
        (first, 4, Bias::Right, 5),
        (first, 6, Bias::Left, 6),
        (first, 6, Bias::Right, 7),
        (first, 7, Bias::Left, 7),
        (first, 9, Bias::Left, 9),
        (second, 3, Bias::Left, 2),
        (buffer.version(), 4, Bias::Left, 4),
    ];

    for (version, offset, bias, expected) in cases {
        // Act
        let mapped = buffer.map_offset(ByteOffset::new(offset), version, bias);

        // Assert
        assert_eq!(mapped, Ok(ByteOffset::new(expected)), "offset {offset} at version {version} with {bias:?}");
    }
}

#[test]
fn map_offset_when_the_version_is_newer_than_the_buffer_should_fail() {
    // Arrange
    let buffer = TextBuffer::new("text");

    // Act
    let mapped = buffer.map_offset(ByteOffset::new(1), TextVersion::new(5), Bias::Left);

    // Assert
    assert_eq!(mapped, Err(TextError::UnknownVersion { version: TextVersion::new(5), current: TextVersion::default() }));
}

/// Returns a strategy for a text and an edit of it whose range lies on character boundaries.
///
/// The boundaries are derived from the text, never filtered from arbitrary offsets, so every generated case is valid.
fn text_with_edit() -> impl Strategy<Value = (String, usize, usize, String)> {
    ("[a\u{e9}\u{4e2d}\\n\\r ]{0,40}", "[x\u{1d11e}\\n]{0,8}").prop_flat_map(|(text, replacement)| {
        let boundaries: Vec<usize> = text.char_indices().map(|(index, _)| index).chain([text.len()]).collect();
        let boundary_count = boundaries.len();
        (Just(text), Just(boundaries), 0..boundary_count, 0..boundary_count, Just(replacement)).prop_map(|(text, boundaries, first, second, replacement)| {
            let start = boundaries.get(first.min(second)).copied().unwrap_or_default();
            let end = boundaries.get(first.max(second)).copied().unwrap_or_default();
            (text, start, end, replacement)
        })
    })
}

#[test]
fn display_when_units_are_formatted_should_show_their_numbers() {
    // Arrange
    let version = TextVersion::default().next();

    // Act
    let shown = (ByteOffset::new(12).to_string(), LineIndex::new(3).to_string(), version.to_string());

    // Assert
    assert_eq!(shown, ("12".to_owned(), "3".to_owned(), "1".to_owned()));
    assert_eq!(TextVersion::new(7).get(), 7);
}

proptest! {
    #[test]
    fn apply_when_an_edit_is_valid_should_match_replacing_in_a_string((text, start, end, replacement) in text_with_edit()) {
        // Arrange
        let mut buffer = TextBuffer::new(&text);
        let mut expected = text.clone();
        expected.replace_range(start..end, &replacement);

        // Act
        let snapshot = buffer.apply(&[TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), replacement.clone())]).expect("the strategy only produces valid edits");

        // Assert
        prop_assert_eq!(snapshot.to_text(), expected);
        prop_assert_eq!(buffer.map_offset(ByteOffset::new(start), TextVersion::default(), Bias::Left), Ok(ByteOffset::new(start)));
        prop_assert_eq!(buffer.map_offset(ByteOffset::new(text.len()), TextVersion::default(), Bias::Right), Ok(ByteOffset::new(text.len() - (end - start) + replacement.len())));
    }
}
