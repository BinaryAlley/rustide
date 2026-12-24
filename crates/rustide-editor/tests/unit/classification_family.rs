//! Unit tests for [`ClassificationFamily`].

use rustide_syntax::Classification;

use crate::classification_family::ClassificationFamily;

#[test]
fn of_when_the_classification_is_a_kind_of_something_should_return_the_family_of_that() {
    // Arrange
    let cases = [
        (Classification::VARIABLE_LOCAL, ClassificationFamily::Name),
        (Classification::TYPE_RECORD_STRUCT, ClassificationFamily::Name),
        (Classification::new("macro.attribute"), ClassificationFamily::Name),
        (Classification::KEYWORD_CONTROL, ClassificationFamily::Keyword),
        (Classification::OPERATOR_OVERLOADED, ClassificationFamily::Sign),
        (Classification::PUNCTUATION, ClassificationFamily::Sign),
        (Classification::LINK, ClassificationFamily::Link),
        (Classification::COMMENT_DOCUMENTATION_ATTRIBUTE, ClassificationFamily::Comment),
        (Classification::STRING_ESCAPE, ClassificationFamily::String),
        (Classification::REGEX_GROUP, ClassificationFamily::String),
        (Classification::JSON_PROPERTY_NAME, ClassificationFamily::String),
        (Classification::NUMBER, ClassificationFamily::Number),
        (Classification::PREPROCESSOR_TEXT, ClassificationFamily::Preprocessor),
        (Classification::INACTIVE, ClassificationFamily::Inactive),
    ];

    for (classification, expected) in cases {
        // Act
        let family = ClassificationFamily::of(classification);

        // Assert
        assert_eq!(family, expected, "classification: {classification}");
    }
}

#[test]
fn is_known_to_syntax_when_only_the_meaning_tells_should_return_false() {
    // Arrange
    let cases = [
        (ClassificationFamily::Name, false),
        (ClassificationFamily::Keyword, false),
        (ClassificationFamily::Sign, false),
        (ClassificationFamily::Link, false),
        (ClassificationFamily::Comment, true),
        (ClassificationFamily::String, true),
        (ClassificationFamily::Number, true),
        (ClassificationFamily::Preprocessor, true),
        (ClassificationFamily::Inactive, true),
    ];

    for (family, expected) in cases {
        // Act
        let is_known = family.is_known_to_syntax();

        // Assert
        assert_eq!(is_known, expected, "family: {family:?}");
    }
}
