//! Unit tests for [`NamespaceDeclarations`], whose names users have in their settings files.

use crate::namespace_declarations::{NAMESPACE_DECLARATIONS, NamespaceDeclarations};

/// Covers OPTCSHARP-005 and ADR 0004: the names never change.
#[test]
fn serialize_when_given_each_choice_should_use_its_name_in_the_settings_file() {
    // Arrange
    let cases = [(NamespaceDeclarations::FileScoped, r#""file-scoped""#), (NamespaceDeclarations::BlockScoped, r#""block-scoped""#)];

    for (choice, name) in cases {
        // Act
        let json = serde_json::to_string(&choice).expect("a choice always serializes");
        let read: NamespaceDeclarations = serde_json::from_str(name).expect("the name is known");

        // Assert
        assert_eq!((json.as_str(), read), (name, choice));
    }
}

/// Covers FILEOP-029.
#[test]
fn namespace_declarations_when_the_user_has_chosen_nothing_should_be_file_scoped() {
    // Assert
    assert_eq!(NAMESPACE_DECLARATIONS.default, NamespaceDeclarations::FileScoped);
}
