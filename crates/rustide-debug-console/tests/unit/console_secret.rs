//! Unit tests for [`ConsoleSecret`].

use crate::ConsoleSecret;

/// Covers DEBUGRUN-146: 256 bits as 64 small hexadecimal digits, and another one each time.
#[test]
fn random_when_called_twice_should_draw_two_different_secrets_of_64_digits() {
    // Act
    let secrets = [ConsoleSecret::random(), ConsoleSecret::random()];

    // Assert
    let [Ok(first), Ok(second)] = secrets else { panic!("no secret was drawn: {secrets:?}") };
    for secret in [&first, &second] {
        let is_written_right = secret.expose().len() == 64 && secret.expose().bytes().all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f'));
        assert!(is_written_right, "written otherwise: {}", secret.expose());
    }
    assert_ne!(first, second);
}

/// Covers DEBUGRUN-146: no log can hold a secret by accident.
#[test]
fn debug_when_formatted_should_not_tell_the_secret() {
    // Arrange
    let secret = ConsoleSecret::new("5ec2e7".to_owned());

    // Act
    let text = format!("{secret:?}");

    // Assert
    assert!(!text.contains("5ec2e7"), "told: {text}");
}
