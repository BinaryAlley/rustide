//! Unit tests for [`StoredText`].

use crate::{RepositoryPath, StoredText};

#[test]
fn line_count_when_called_should_count_as_git_does() {
    // Arrange
    let cases = [("empty", "", 0), ("one open line", "a", 1), ("one line", "a\n", 1), ("an open line at the end", "a\r\nb", 2), ("empty lines", "\n\n", 2)];

    for (case, text, expected) in cases {
        let stored = StoredText { path: RepositoryPath::from_bytes(b"a.txt".to_vec()), text: text.to_owned() };

        // Act
        let count = stored.line_count();

        // Assert
        assert_eq!(count, expected, "case: {case}");
    }
}
