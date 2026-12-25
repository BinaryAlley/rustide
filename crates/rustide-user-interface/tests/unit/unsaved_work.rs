//! Unit tests for the messages of [`super::UnsavedWork`].

use super::*;

/// Covers RECOVER-015: the message names the document and says why it is not kept.
#[test]
fn refusal_of_when_a_document_is_not_copied_should_name_it_and_the_reason() {
    // Arrange
    let errors =
        [RecoveryError::TooLarge { limit: 64 }, RecoveryError::Unwritable { reason: "the drive is full".to_owned() }, RecoveryError::TooMany { limit: 9 }];

    // Act
    let messages = errors.map(|error| refusal_of("Customer.cs", &error));

    // Assert
    let expected = [
        "Customer.cs is too large to be kept for a crash. Save it often.",
        "Unsaved changes in Customer.cs cannot be kept for a crash: the drive is full",
        "Unsaved changes in Customer.cs cannot be kept for a crash: more than 9 documents have unsaved changes",
    ];
    assert_eq!(messages, expected);
}
