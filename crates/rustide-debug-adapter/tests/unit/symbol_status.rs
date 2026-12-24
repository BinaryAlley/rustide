//! Unit tests for [`has_symbols`].

use crate::has_symbols;

#[test]
fn has_symbols_when_called_should_know_the_words_of_the_debugger_only() {
    // Arrange
    let cases = [("Symbols loaded.", Some(true)), ("Symbols not found.", Some(false)), ("symbols loaded", None), ("Skipped.", None), ("", None)];

    for (status, expected) in cases {
        // Act
        let result = has_symbols(status);

        // Assert
        assert_eq!(result, expected, "status: {status:?}");
    }
}
