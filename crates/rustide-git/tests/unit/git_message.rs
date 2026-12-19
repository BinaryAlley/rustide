//! Unit tests for [`GitMessage`].

use proptest::prelude::*;

use crate::GitMessage;

/// Covers GITBASE-036 and GITBASE-091: no secret in an address is ever kept, wherever the address stands; the rest is unchanged.
#[test]
fn from_output_when_the_text_holds_addresses_should_take_out_what_can_be_secret() {
    // Arrange
    let cases = [
        ("fatal: unable to access 'https://ada:s3cret@example.invalid/shop.git/': 403", "fatal: unable to access 'https://***@example.invalid/shop.git/': 403"),
        ("https://token@example.invalid/a and https://other:t0ken@example.invalid/b", "https://***@example.invalid/a and https://***@example.invalid/b"),
        ("https://ada:p@ss@example.invalid/a", "https://***@example.invalid/a"),
        ("https://example.invalid/a?token=s3cret next", "https://example.invalid/a*** next"),
        ("<https://example.invalid/a#s3cret>", "<https://example.invalid/a***>"),
        ("ssh://git@example.invalid:22/shop.git", "ssh://***@example.invalid:22/shop.git"),
        ("git@example.invalid:shop.git", "git@example.invalid:shop.git"),
        ("write to ada@example.invalid", "write to ada@example.invalid"),
        ("https://example.invalid/team/@scope/package", "https://example.invalid/team/@scope/package"),
        ("what? #1 is wrong", "what? #1 is wrong"),
        ("://", "://"),
    ];

    for (output, expected) in cases {
        // Act
        let message = GitMessage::from_output(output.as_bytes());

        // Assert
        assert_eq!(message.as_str(), expected);
    }
}

#[test]
fn from_output_when_the_bytes_are_not_text_should_keep_what_can_be_read() {
    // Act
    let message = GitMessage::from_output(b"fatal: caf\xe9\r\nhint: second line\r\n\r\n");

    // Assert
    assert_eq!(message.as_str(), "fatal: caf\u{fffd}\nhint: second line");
    assert!(!message.is_shortened());
}

/// Covers GITBASE-094.
#[test]
fn from_output_when_the_text_is_very_long_should_keep_its_end_and_say_so() {
    // Arrange
    let output = "ä".repeat(GitMessage::MAXIMUM_LENGTH) + "the end";

    // Act
    let message = GitMessage::from_output(output.as_bytes());

    // Assert
    assert!(message.is_shortened());
    assert!(message.as_str().len() <= GitMessage::MAXIMUM_LENGTH, "length: {}", message.as_str().len());
    assert!(message.as_str().len() > GitMessage::MAXIMUM_LENGTH / 2, "length: {}", message.as_str().len());
    assert!(message.as_str().ends_with("the end"));
}

/// A secret must not survive because the text was cut in the middle of its address.
#[test]
fn from_output_when_an_address_is_cut_should_not_leave_its_secret() {
    // Arrange
    let after = " ".repeat(GitMessage::MAXIMUM_LENGTH - "cret@example.invalid/a".len());
    let output = format!("https://ada:s3cret@example.invalid/a{after}");

    // Act
    let message = GitMessage::from_output(output.as_bytes());

    // Assert
    assert!(!message.as_str().contains("cret"), "kept: {:?}", message.as_str().trim());
}

/// Covers GITBASE-091: a password with a slash makes an address that Git refuses, and Git then repeats it.
#[test]
fn from_output_when_a_password_holds_a_slash_should_take_out_all_of_it() {
    // Arrange
    let cases = [
        ("fatal: bad port in 'https://ada:s3/cret@example.invalid/a'", "fatal: bad port in 'https://***@example.invalid/a'"),
        ("https://ada:s3?c#ret@example.invalid/a", "https://***@example.invalid/a"),
        ("https://example.invalid/a,https://ada:s3cret@example.invalid/b", "https://example.invalid/a,https://***@example.invalid/b"),
        ("https://example.invalid:8443/@scope", "https://example.invalid:8443/@scope"),
    ];

    for (output, expected) in cases {
        // Act
        let message = GitMessage::from_output(output.as_bytes());

        // Assert
        assert_eq!(message.as_str(), expected);
    }
}

proptest! {
    #[test]
    fn from_output_when_an_address_has_a_secret_should_never_keep_it(before in "[ a-z'(]{0,8}", user in "[a-z]{0,8}", secret in "[A-Z0-9:@]{8,24}", after in "[ '),]{0,4}") {
        // Arrange
        let output = format!("{before}https://{user}:{secret}@example.invalid/shop.git{after}");

        // Act
        let message = GitMessage::from_output(output.as_bytes());

        // Assert
        prop_assert!(!message.as_str().contains(&secret), "{}", message.as_str());
    }
}
