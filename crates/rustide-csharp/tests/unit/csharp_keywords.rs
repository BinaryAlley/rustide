//! Unit tests for C#'s keyword lists.

use rustide_syntax::Classification;

use crate::csharp_keywords::{keyword_classification, keyword_patterns};

#[test]
fn keyword_classification_when_given_words_should_tell_control_keywords_keywords_and_names_apart() {
    // Arrange
    let cases = [
        ("a control keyword", "return", Some(Classification::KEYWORD_CONTROL)),
        ("a built-in type", "int", Some(Classification::KEYWORD)),
        ("a modifier", "static", Some(Classification::KEYWORD)),
        ("a name", "count", None),
    ];

    for (case, word, expected) in cases {
        // Act
        let classification = keyword_classification(word);

        // Assert
        assert_eq!(classification, expected, "case: {case}");
    }
}

#[test]
fn keyword_patterns_when_called_should_capture_control_keywords_before_other_keywords() {
    // Act
    let patterns = keyword_patterns();

    // Assert
    let control = patterns.find("@keyword.control").expect("there is a control keyword pattern");
    let plain = patterns.find("@keyword\n").expect("there is a keyword pattern");
    assert!(control < plain, "{patterns}");
}
