//! Unit tests for [`SemanticError`].

use crate::SemanticError;

#[test]
fn fmt_when_the_language_service_gave_its_words_should_pass_them_through_unchanged() {
    // Arrange
    let cases = [
        ("unavailable", SemanticError::Unavailable { reason: "The host exited with code 3.".to_owned() }, "The host exited with code 3."),
        (
            "failed",
            SemanticError::Failed { message: "Document 'Shelf.cs' is not in the workspace.".to_owned() },
            "Document 'Shelf.cs' is not in the workspace.",
        ),
    ];

    for (case, error, words) in cases {
        // Act
        let message = error.to_string();

        // Assert
        assert!(message.ends_with(words), "case: {case}: {message}");
        assert!(message.len() > words.len(), "case: {case}: the message says what failed before the language service's words: {message}");
    }
}
