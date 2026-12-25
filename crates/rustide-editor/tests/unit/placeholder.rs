//! Unit tests for the codes that stand for characters that cannot be seen.

use crate::Placeholder;

/// Covers INVISCHAR-011: the placeholder names the character by its code, and has a column for each letter of it.
#[test]
fn code_when_called_should_name_the_character_in_as_many_letters_as_it_has_columns() {
    for (character, expected) in
        [('\u{202e}', "U+202E"), ('\u{61c}', "U+061C"), ('\0', "U+0000"), ('\u{ffff}', "U+FFFF"), ('\u{e0041}', "U+E0041"), (char::MAX, "U+10FFFF")]
    {
        // Act
        let placeholder = Placeholder::new(character);

        // Assert
        assert_eq!(placeholder.code(), expected);
        assert_eq!(placeholder.columns(), expected.len(), "{expected}");
    }
}
