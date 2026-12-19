//! Unit tests for [`EditedText`].

use crate::{Bias, ByteOffset, EditedText, TextBuffer, TextEdit, TextError, TextSnapshot, TextVersion, apply_edits, edited_text::MANY_EDITS};

/// Returns the edit that replaces the bytes from `start` to `end` by `text`.
fn replacing(start: usize, end: usize, text: &str) -> TextEdit {
    TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), text)
}

/// Returns a text of `line_count` lines and the edits that replace one word in each.
fn one_edit_per_line(line_count: usize) -> (String, Vec<TextEdit>) {
    let line = "pr\u{e9} cart\r\n";
    let edits = (0..line_count).map(|index| index * line.len()).map(|start| replacing(start + 5, start + 9, "b\u{e0}g\n!")).collect();
    (line.repeat(line_count), edits)
}

#[test]
fn new_when_there_are_few_or_many_edits_should_give_the_same_text_as_making_them() {
    for line_count in [1, MANY_EDITS - 1, MANY_EDITS, 3 * MANY_EDITS] {
        // Arrange
        let (text, edits) = one_edit_per_line(line_count);
        let before = TextSnapshot::new(&text, TextVersion::new(4));

        // Act
        let edited = EditedText::new(&before, &edits).expect("the edits are valid");

        // Assert
        assert!(Ok(edited.after().to_text()) == apply_edits(&text, &edits), "{line_count} edits");
        assert_eq!((edited.before().version(), edited.after().version()), (TextVersion::new(4), TextVersion::new(5)));
        assert_eq!(edited.after().line_count(), 2 * line_count + 1);
    }
}

#[test]
fn new_when_the_edits_do_not_fit_should_refuse_them() {
    // Arrange
    let (text, mut edits) = one_edit_per_line(MANY_EDITS);
    let before = TextSnapshot::new(&text, TextVersion::default());
    edits.push(replacing(0, 1, ""));

    // Act
    let outcomes =
        [EditedText::new(&before, &edits), EditedText::new(&before, &[replacing(3, 5, "")]), EditedText::new(&before, &[replacing(5, text.len() + 1, "")])];

    // Assert
    let [out_of_order, inside_a_character, too_long] = outcomes.map(Result::err);
    assert_eq!(out_of_order, Some(TextError::OverlappingEdits { offset: ByteOffset::new(0) }));
    assert_eq!(inside_a_character, Some(TextError::NotCharacterBoundary { offset: ByteOffset::new(3) }));
    assert!(matches!(too_long, Some(TextError::OutOfBounds { .. })), "{too_long:?}");
}

#[test]
fn reversed_when_put_after_the_change_should_bring_the_text_and_its_places_back() {
    // Arrange
    let (text, edits) = one_edit_per_line(3);
    let mut buffer = TextBuffer::new(&text);
    let edited = EditedText::new(&buffer.snapshot(), &edits).expect("the edits are valid");
    buffer.put(&edited).expect("the version is the same");
    buffer.apply(&[replacing(0, 0, "x")]).expect("the edit is valid");
    buffer.apply(&[replacing(0, 1, "")]).expect("the edit is valid");
    let version = buffer.version();

    // Act
    let snapshot = buffer.put(&edited.reversed(version)).expect("the version is the same");

    // Assert
    assert_eq!((snapshot.to_text(), snapshot.version()), (text, version.next()));
    let last_line = ByteOffset::new(2 * 11);
    assert_eq!(buffer.map_offset(last_line, TextVersion::default(), Bias::Left), Ok(last_line));
}

#[test]
fn put_when_the_text_has_another_version_should_change_nothing() {
    // Arrange
    let mut buffer = TextBuffer::new("cart");
    let edited = EditedText::new(&buffer.snapshot(), &[replacing(0, 4, "bag")]).expect("the edit is valid");
    buffer.apply(&[replacing(0, 0, "a ")]).expect("the edit is valid");

    // Act
    let outcome = buffer.put(&edited);

    // Assert
    assert_eq!(outcome, Err(TextError::OtherVersion { version: TextVersion::default(), current: TextVersion::new(1) }));
    assert_eq!(buffer.snapshot().to_text(), "a cart");
}

#[test]
fn touches_when_a_range_reaches_an_edit_should_hold() {
    // Arrange
    let before = TextSnapshot::new("one two three four", TextVersion::default());
    // "1 two four": a replacement at the start, and "three " taken away before "four".
    let edited = EditedText::new(&before, &[replacing(0, 3, "1"), replacing(8, 14, "")]).expect("the edits are valid");

    for (start, end, expected) in [(0, 1, true), (1, 6, false), (5, 7, true), (6, 7, true), (7, 10, false), (0, 10, true), (1, 1, false)] {
        // Act
        let is_touched = edited.touches(&(ByteOffset::new(start)..ByteOffset::new(end)));

        // Assert
        assert_eq!(is_touched, expected, "{start}..{end}");
    }
}
