//! Unit tests for what is said when an item was not renamed.

use std::path::PathBuf;

use rustide_user_interface::{FileChangesError, FileRenameError, LeftFile};
use rustide_workspace::{FailureReason, NewItemNameError};

use super::message_of;

/// Covers FILEOP-074, FILEOP-095, FILEOP-180, FILEOP-181 and FILEOP-083: each reason is one sentence in our words with the name of the item.
#[test]
fn message_of_when_a_rename_failed_should_name_the_item_and_the_reason() {
    let path = |name: &str| PathBuf::from("shop").join(name);
    let in_use = || FileRenameError::Failed { path: path("Order.cs"), reason: FailureReason::InUse };
    let cases = [
        (FileRenameError::AlreadyExists { path: path("New.cs") }.into(), "New.cs already exists here.".to_owned()),
        (FileRenameError::Name { name: "Con".to_owned(), error: NewItemNameError::Reserved }.into(), "Windows reserves this name.".to_owned()),
        (FileRenameError::Link { path: path("Order.cs") }.into(), "Order.cs is a link, which has no name of its own.".to_owned()),
        (in_use().into(), format!("Order.cs could not be renamed: {}.", FailureReason::InUse)),
        (
            FileRenameError::Document { path: path("Line.cs"), reason: "was closed meanwhile" }.into(),
            "Order.cs could not be renamed, because Line.cs was closed meanwhile.".to_owned(),
        ),
        (FileRenameError::Missing { path: path("Order.cs") }.into(), "Order.cs could not be renamed: 'Order.cs' is not there any more.".to_owned()),
        (
            FileChangesError::File { path: path("Shop.csproj"), reason: "is write-protected".to_owned() },
            "Order.cs could not be renamed: 'Shop.csproj' is write-protected.".to_owned(),
        ),
        (FileChangesError::Outdated { path: path("Shop.csproj") }, "Order.cs could not be renamed: 'Shop.csproj' has changed meanwhile.".to_owned()),
        (FileChangesError::Refused { refusal: "Not allowed.".to_owned() }, "Not allowed.".to_owned()),
        (
            FileChangesError::NotPutBack {
                cause: Box::new(in_use().into()),
                left: vec![LeftFile { path: path("New.Designer.cs"), reason: "did not get its old name back".to_owned() }],
            },
            format!("Order.cs could not be renamed: {}. New.Designer.cs did not get its old name back.", FailureReason::InUse),
        ),
    ];
    for (error, expected) in cases {
        // Act
        let message = message_of("Order.cs", &error);

        // Assert
        assert_eq!(message, expected, "{error:?}");
    }
}
