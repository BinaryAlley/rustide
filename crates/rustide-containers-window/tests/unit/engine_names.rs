//! Unit tests for checking what Rustide hands to the client of a container engine (CONTAINERS-105).

use crate::{
    engine_names::{checked_container_id, checked_image_name},
    error::EngineError,
};

/// Covers CONTAINERS-105: the boundaries of the length and of the characters.
#[test]
fn checked_container_id_when_called_should_accept_only_12_to_64_small_hexadecimal_digits() {
    // Arrange
    let cases = [
        ("the shortest", "0123456789ab".to_owned(), true),
        ("the longest", "0123456789abcdef".repeat(4), true),
        ("one too short", "0123456789a".to_owned(), false),
        ("one too long", format!("{}0", "0123456789abcdef".repeat(4)), false),
        ("nothing", String::new(), false),
        ("a capital digit", "0123456789AB".to_owned(), false),
        ("another letter", "0123456789ag".to_owned(), false),
        ("an option of the client", "--volumes0123".to_owned(), false),
        ("a space", "0123456789ab cd".to_owned(), false),
        ("a line break", "0123456789ab\n".to_owned(), false),
        ("a digit of another script", "०१२३४५६७८९०१".to_owned(), false),
    ];

    for (case, id, is_accepted) in cases {
        // Act
        let checked = checked_container_id(&id);

        // Assert
        let expected = if is_accepted { Ok(id.as_str()) } else { Err(EngineError::RefusedName) };
        assert_eq!(checked, expected, "case: {case}");
    }
}

/// Covers CONTAINERS-105: the boundaries of the length and of the characters.
#[test]
fn checked_image_name_when_called_should_accept_only_names_of_the_allowed_characters_that_begin_with_a_letter_or_digit() {
    // Arrange
    let cases = [
        ("a name with a tag", "sample/web-shop:1.0".to_owned(), true),
        ("a name with a host and a port", "registry.example.test:5000/sample/web_shop:1.0".to_owned(), true),
        ("an identifier", format!("sha256:{}", "0123456789abcdef".repeat(4)), true),
        ("a name with a digest", format!("sample/web-shop@sha256:{}", "0123456789abcdef".repeat(4)), true),
        ("the longest", "a".repeat(512), true),
        ("one too long", "a".repeat(513), false),
        ("nothing", String::new(), false),
        ("an option of the client", "--force".to_owned(), false),
        ("a name that begins with a dot", ".hidden".to_owned(), false),
        ("a name that begins with a slash", "/sample".to_owned(), false),
        ("a space", "sample web".to_owned(), false),
        ("a quote", "sample\"web".to_owned(), false),
        ("the client's word for no name", "<none>:<none>".to_owned(), false),
        ("a letter of another script", "магазин:1.0".to_owned(), false),
        ("a line break", "sample\n".to_owned(), false),
    ];

    for (case, name, is_accepted) in cases {
        // Act
        let checked = checked_image_name(&name);

        // Assert
        let expected = if is_accepted { Ok(name.as_str()) } else { Err(EngineError::RefusedName) };
        assert_eq!(checked, expected, "case: {case}");
    }
}
