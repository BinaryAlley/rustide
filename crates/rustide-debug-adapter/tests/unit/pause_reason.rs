//! Unit tests for [`PauseReason`].

use crate::PauseReason;

#[test]
fn deserialize_when_json_is_a_reason_of_the_protocol_should_return_it() {
    // Arrange
    let cases = [
        ("step", PauseReason::Step),
        ("breakpoint", PauseReason::Breakpoint),
        ("exception", PauseReason::Exception),
        ("pause", PauseReason::Requested),
        ("entry", PauseReason::Entry),
    ];

    for (name, expected) in cases {
        // Act
        let reason = serde_json::from_str::<PauseReason>(&format!("\"{name}\""));

        // Assert
        assert_eq!(reason.ok(), Some(expected), "case: {name}");
    }
}

#[test]
fn deserialize_when_json_is_an_unknown_reason_should_fail() {
    // Act
    let result = serde_json::from_str::<PauseReason>(r#""goto""#);

    // Assert
    let error = result.expect_err("a reason this crate does not know must be rejected");
    assert!(error.to_string().contains("goto"), "unexpected error: {error}");
}
