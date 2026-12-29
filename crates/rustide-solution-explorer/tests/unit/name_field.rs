//! Unit tests for the field in which the name of a file or folder is edited.

use crate::name_field::stem_length;

/// Covers FILEOP-071: the part before the last dot is selected at first, and all of a name that has no extension.
#[test]
fn stem_length_when_a_name_has_dots_should_end_before_the_last_one_that_is_not_the_first_character() {
    let cases = [("Customer.cs", "Customer"), ("Form1.Designer.cs", "Form1.Designer"), (".gitignore", ".gitignore"), ("LICENSE", "LICENSE"), ("", "")];

    for (name, expected) in cases {
        // Act
        let length = stem_length(name);

        // Assert
        assert_eq!(name.get(..length), Some(expected), "{name}");
    }
}
