//! Unit tests for the checks that all messages share.

use crate::{
    ProtocolError,
    field_check::{check_count, check_length, check_not_empty, check_optional, invalid},
};

#[test]
fn check_length_when_a_text_is_at_the_limit_should_count_characters_and_not_bytes() {
    // Act
    let result = check_length("name", "ééé", 3);

    // Assert
    assert_eq!(result, Ok(()));
}

#[test]
fn check_length_when_a_text_is_past_the_limit_should_name_the_field() {
    // Act
    let result = check_length("name", "éééé", 3);

    // Assert
    assert!(matches!(&result, Err(ProtocolError::InvalidMessage { reason }) if reason.contains("`name`")), "unexpected result: {result:?}");
}

#[test]
fn check_optional_when_there_is_a_text_should_check_it() {
    // Arrange
    let cases = [("no text", None, true), ("a short text", Some("ab"), true), ("a long text", Some("abc"), false)];

    for (case, text, expected) in cases {
        // Act
        let result = check_optional("name", text, 2);

        // Assert
        assert_eq!(result.is_ok(), expected, "case: {case}");
    }
}

#[test]
fn check_count_when_a_list_is_past_the_limit_should_fail() {
    // Arrange
    let cases = [("an empty list", 0, true), ("at the limit", 2, true), ("past the limit", 3, false)];

    for (case, count, expected) in cases {
        // Act
        let result = check_count("names", &vec![(); count], 2);

        // Assert
        assert_eq!(result.is_ok(), expected, "case: {case}");
    }
}

#[test]
fn check_not_empty_when_a_field_is_empty_should_name_it() {
    // Act
    let results = [check_not_empty("names", false), check_not_empty("names", true)];

    // Assert
    assert_eq!(results, [Ok(()), Err(invalid("the field `names` is empty".to_owned()))]);
}
