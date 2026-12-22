//! Unit tests for [`BreakpointLine`].

use crate::BreakpointLine;

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Act
    let json = serde_json::to_string(&BreakpointLine { line: 37 }).expect("a breakpoint line always serializes");

    // Assert
    assert_eq!(json, r#"{"line":37}"#);
}

#[test]
fn deserialize_when_json_is_not_the_wire_format_should_fail() {
    // Arrange
    let cases = [("an unknown field", r#"{"line":1,"condition":"round == 3"}"#, "condition"), ("a line before the first", r#"{"line":-1}"#, "-1")];

    for (case, json, expected) in cases {
        // Act
        let result = serde_json::from_str::<BreakpointLine>(json);

        // Assert
        let error = result.expect_err("a breakpoint line that is not the wire format must be rejected");
        assert!(error.to_string().contains(expected), "case: {case}, unexpected error: {error}");
    }
}
