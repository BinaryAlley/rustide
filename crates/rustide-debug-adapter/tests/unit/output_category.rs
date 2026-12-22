//! Unit tests for [`OutputCategory`].

use crate::OutputCategory;

#[test]
fn deserialize_when_json_is_a_category_of_the_protocol_should_return_it() {
    // Arrange
    let cases = [("console", OutputCategory::Debugger), ("stdout", OutputCategory::StandardOutput), ("stderr", OutputCategory::StandardError)];

    for (name, expected) in cases {
        // Act
        let category = serde_json::from_str::<OutputCategory>(&format!("\"{name}\""));

        // Assert
        assert_eq!(category.ok(), Some(expected), "case: {name}");
    }
}

#[test]
fn deserialize_when_json_is_an_unknown_category_should_fail() {
    // Act
    let result = serde_json::from_str::<OutputCategory>(r#""telemetry""#);

    // Assert
    let error = result.expect_err("a category this crate does not know must be rejected");
    assert!(error.to_string().contains("telemetry"), "unexpected error: {error}");
}
