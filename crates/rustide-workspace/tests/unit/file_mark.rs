//! Unit tests for [`FileMark`].

use super::FileMark;

/// Covers OUTSIDE-040, "What decides is what the file holds": the content byte for byte, also where the text reads the same.
#[test]
fn of_when_the_content_differs_in_any_byte_should_be_another_mark() {
    // Arrange
    let mark = FileMark::of(b"one\ntwo\n");

    for (content, is_same) in
        [(&b"one\ntwo\n"[..], true), (b"one\r\ntwo\r\n", false), (b"\xef\xbb\xbfone\ntwo\n", false), (b"one\ntwp\n", false), (b"one\ntwo", false), (b"", false)]
    {
        // Act
        let other = FileMark::of(content);

        // Assert
        assert_eq!(other == mark, is_same, "{content:?}");
    }
}
