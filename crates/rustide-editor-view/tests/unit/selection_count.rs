//! Unit tests for what the item of the bottom bar says of a selection (SELCOUNT-001 in specs/editor/selection-count.md).

use crate::selection_count::selection_count_text;

/// Covers SELCOUNT-001: each part is there only when it has something to tell.
#[test]
fn selection_count_text_when_called_should_say_only_what_there_is() {
    // Arrange
    let cases = [(0, 1, None), (12, 1, Some("Sel: 12")), (12, 3, Some("Sel: 12   Carets: 3")), (0, 3, Some("Carets: 3"))];

    for (characters, carets, expected) in cases {
        // Act
        let text = selection_count_text(characters, carets);

        // Assert
        assert_eq!(text.as_deref(), expected, "{characters} characters, {carets} carets");
    }
}
