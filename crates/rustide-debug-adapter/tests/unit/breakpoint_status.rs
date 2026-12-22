//! Unit tests for [`BreakpointStatus`]. The wire formats are those that netcoredbg 3.2.0 wrote for a small program of our own.

use crate::{AdapterBreakpointId, BreakpointStatus, SourceFile};

#[test]
fn deserialize_when_the_breakpoint_waits_for_its_code_should_return_it_as_not_bound_with_the_reason() {
    // Arrange
    let json = r#"{"id":1,"line":37,"message":"The breakpoint is pending and will be resolved when debugging starts.","verified":false}"#;

    // Act
    let status = serde_json::from_str::<BreakpointStatus>(json);

    // Assert
    let expected = BreakpointStatus {
        id: AdapterBreakpointId::new(1),
        line: 37,
        is_bound: false,
        message: Some("The breakpoint is pending and will be resolved when debugging starts.".to_owned()),
        end_line: None,
        source: None,
    };
    assert_eq!(status.ok(), Some(expected));
}

#[test]
fn deserialize_when_the_breakpoint_is_bound_should_return_the_line_it_is_at() {
    // Arrange
    let json = r#"{"endLine":32,"id":2,"line":32,"source":{"name":"Program.cs","path":"C:\\shop\\Program.cs"},"verified":true}"#;

    // Act
    let status = serde_json::from_str::<BreakpointStatus>(json);

    // Assert
    let expected = BreakpointStatus {
        id: AdapterBreakpointId::new(2),
        line: 32,
        is_bound: true,
        message: None,
        end_line: Some(32),
        source: Some(SourceFile { name: "Program.cs".to_owned(), path: "C:\\shop\\Program.cs".to_owned() }),
    };
    assert_eq!(status.ok(), Some(expected));
}

#[test]
fn deserialize_when_the_breakpoint_is_not_as_the_debugger_writes_it_should_fail() {
    // Arrange
    let cases = [
        ("an unknown field", r#"{"id":1,"line":1,"verified":true,"column":4}"#, "column"),
        ("no word on whether it is bound", r#"{"id":1,"line":1}"#, "verified"),
        ("no identifier", r#"{"line":1,"verified":true}"#, "id"),
    ];

    for (case, json, expected) in cases {
        // Act
        let result = serde_json::from_str::<BreakpointStatus>(json);

        // Assert
        let error = result.expect_err("a breakpoint that is not as the debugger writes it must be rejected");
        assert!(error.to_string().contains(expected), "case: {case}, unexpected error: {error}");
    }
}
