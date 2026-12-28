//! Unit tests for the form of a new name.

use super::can_be_name;

/// Covers RENAME-013 and RENAME-035: only what is surely no name is refused without the language.
#[test]
fn can_be_name_when_the_form_tells_should_refuse_only_what_is_surely_none() {
    let longest = "a".repeat(512);
    let too_long = "a".repeat(513);
    let cases = [
        ("Hamper", true),
        ("_1", true),
        ("class", true),
        ("Körbe", true),
        ("篮子", true),
        (longest.as_str(), true),
        (too_long.as_str(), false),
        ("1a", false),
        ("a b", false),
        ("a\u{a0}b", false),
        ("a-b", false),
        ("a.b", false),
        ("@@a", false),
    ];
    for (name, expected) in cases {
        // Act
        let can_be = can_be_name(name);

        // Assert
        assert_eq!(can_be, expected, "{name}");
    }
}
