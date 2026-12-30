//! Unit tests for the messages of [`super`].

use std::path::PathBuf;

use rustide_user_interface::TransferError;

use super::{message_of_failures, sentence_of};

/// Covers FILEOP-125 and FILEOP-180: each sentence says what is with the file, also when it was copied and its original stayed.
#[test]
fn sentence_of_when_something_failed_should_say_what_is_with_the_file() {
    // Arrange
    let path = PathBuf::from("Models").join("Customer.cs");
    let cases = [
        (TransferError::Changed, "Customer.cs could not be pasted, because it has changed meanwhile."),
        (
            TransferError::OriginalLeft { reason: "it is in use".to_owned() },
            "Customer.cs is there twice now, because it was copied, but the original could not be deleted: it is in use.",
        ),
    ];

    for (error, expected) in cases {
        // Act
        let sentence = sentence_of(&path, &error, "pasted");

        // Assert
        assert_eq!(sentence, expected);
    }
}

/// Covers FILEOP-143: several failures are counted, and the first one has its reason.
#[test]
fn message_of_failures_when_several_failed_should_count_them() {
    // Arrange
    let failed = [(PathBuf::from("One.cs"), TransferError::Link), (PathBuf::from("Two.cs"), TransferError::Changed)];

    // Act
    let message = message_of_failures(&failed, "added");

    // Assert
    assert!(message.starts_with("2 files could not be added") && message.contains("One.cs") && !message.contains("Two.cs"), "{message}");
}
