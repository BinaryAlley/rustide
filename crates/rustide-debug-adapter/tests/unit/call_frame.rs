//! Unit tests for [`CallFrame`]. The wire formats are those that netcoredbg 3.2.0 wrote for a small program of our own.

use crate::{CallFrame, CallFrameId, SourceFile};

#[test]
fn deserialize_when_the_frame_has_a_source_should_return_the_statement_in_it() {
    // Arrange
    let json = r#"{"column":5,"endColumn":6,"endLine":32,"id":0,"line":32,"moduleId":"{6d1e0a52-6f5e-4c3a-9a6f-0f5c8b2e7d11}","name":"Shop.App.Program.Main()","source":{"name":"Program.cs","path":"C:\\shop\\Program.cs"}}"#;

    // Act
    let frame = serde_json::from_str::<CallFrame>(json);

    // Assert
    let expected = CallFrame {
        id: CallFrameId::new(0),
        name: "Shop.App.Program.Main()".to_owned(),
        source: Some(SourceFile { name: "Program.cs".to_owned(), path: "C:\\shop\\Program.cs".to_owned() }),
        line: 32,
        column: 5,
        end_line: 32,
        end_column: 6,
        module_id: "{6d1e0a52-6f5e-4c3a-9a6f-0f5c8b2e7d11}".to_owned(),
    };
    assert_eq!(frame.ok(), Some(expected));
}

#[test]
fn deserialize_when_the_frame_has_no_source_should_return_it_without_one() {
    // Arrange
    let json = r#"{"column":0,"endColumn":0,"endLine":0,"id":1,"line":0,"moduleId":"","name":"System.Environment.CallEntryPoint()"}"#;

    // Act
    let frame = serde_json::from_str::<CallFrame>(json);

    // Assert
    let expected = CallFrame {
        id: CallFrameId::new(1),
        name: "System.Environment.CallEntryPoint()".to_owned(),
        source: None,
        line: 0,
        column: 0,
        end_line: 0,
        end_column: 0,
        module_id: String::new(),
    };
    assert_eq!(frame.ok(), Some(expected));
}

/// Covers DEBUGRUN-044: the protocol lets a debugger leave out the end of the statement and the module.
#[test]
fn deserialize_when_the_frame_has_only_what_the_protocol_requires_should_return_zeros_for_the_end() {
    // Arrange
    let cases = [(r#""endLine":32,"#, 32), ("", 0)];

    for (end, expected) in cases {
        // Act
        let frame = serde_json::from_str::<CallFrame>(&format!(r#"{{"column":5,{end}"id":1,"line":32,"name":"a"}}"#));

        // Assert
        let told = frame.map(|told| (told.line, told.column, told.end_line, told.end_column, told.module_id)).ok();
        assert_eq!(told, Some((32, 5, expected, 0, String::new())), "{end}");
    }
}

#[test]
fn deserialize_when_the_frame_is_not_as_the_debugger_writes_it_should_fail() {
    // Arrange
    let cases = [
        (
            "an unknown field",
            r#"{"column":0,"endColumn":0,"endLine":0,"id":1,"line":0,"moduleId":"","name":"a","presentationHint":"subtle"}"#,
            "presentationHint",
        ),
        ("no name", r#"{"column":0,"endColumn":0,"endLine":0,"id":1,"line":0,"moduleId":""}"#, "name"),
        ("a line before the first", r#"{"column":0,"endColumn":0,"endLine":0,"id":1,"line":-1,"moduleId":"","name":"a"}"#, "-1"),
    ];

    for (case, json, expected) in cases {
        // Act
        let result = serde_json::from_str::<CallFrame>(json);

        // Assert
        let error = result.expect_err("a frame that is not as the debugger writes it must be rejected");
        assert!(error.to_string().contains(expected), "case: {case}, unexpected error: {error}");
    }
}
