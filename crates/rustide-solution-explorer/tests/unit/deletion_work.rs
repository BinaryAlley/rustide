//! Unit tests for what is said when nothing was deleted.

use std::path::PathBuf;

use rustide_user_interface::FileChangesError;

use super::message_of;

/// Covers FILEOP-095, FILEOP-180 and FILEOP-212: the reason stands with the name of the item, and a refusal for an agent stands alone.
#[test]
fn message_of_when_nothing_was_deleted_should_name_the_item_unless_it_was_refused() {
    let project = PathBuf::from("shop").join("Shop.csproj");
    let cases = [
        (FileChangesError::Outdated { path: project }, "Order.cs could not be deleted: 'Shop.csproj' has changed meanwhile."),
        (FileChangesError::Refused { refusal: "Not allowed.".to_owned() }, "Not allowed."),
    ];
    for (error, expected) in cases {
        // Act
        let message = message_of("Order.cs", &error);

        // Assert
        assert_eq!(message, expected);
    }
}
