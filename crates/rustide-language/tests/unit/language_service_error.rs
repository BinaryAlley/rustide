//! Unit tests for [`LanguageServiceError`].

use crate::LanguageServiceError;

#[test]
fn fmt_when_the_language_service_gave_its_words_should_pass_them_through_unchanged() {
    // Arrange
    let cases = [
        ("unavailable", LanguageServiceError::Unavailable { reason: "The host exited with code 3.".to_owned() }, "The host exited with code 3."),
        (
            "failed",
            LanguageServiceError::Failed { message: "Document 'Shelf.cs' is not in the workspace.".to_owned() },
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

/// Covers GODEF-005: every kind of request ends with this error, so its words name none of them: a search for the places of a symbol that fails did not
/// fail to classify or to complete anything.
#[test]
fn fmt_when_any_request_failed_should_name_no_kind_of_request() {
    // Arrange
    let kinds = ["classif", "complet", "symbol", "definition", "hint", "diagnos", "format"];
    let cases = [
        ("outdated", LanguageServiceError::Outdated),
        ("unavailable", LanguageServiceError::Unavailable { reason: String::new() }),
        ("failed", LanguageServiceError::Failed { message: String::new() }),
    ];

    for (case, error) in cases {
        // Act
        let message = error.to_string().to_lowercase();

        // Assert
        let named: Vec<&str> = kinds.into_iter().filter(|kind| message.contains(kind)).collect();
        assert_eq!(named, Vec::<&str>::new(), "case: {case}: {message}");
    }
}
