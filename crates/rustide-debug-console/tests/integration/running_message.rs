//! Integration tests of the message that names the process of the program (DEBUGRUN-142, DEBUGRUN-147).

use rustide_debug_console::MessageToConsoleHost;

/// Covers DEBUGRUN-147.
#[test]
fn running_when_serialized_should_have_the_wire_format_and_come_back() {
    // Arrange
    let message = MessageToConsoleHost::Running { process_id: 4711 };

    // Act
    let json = serde_json::to_string(&message).expect("a message always serializes");
    let read = serde_json::from_str::<MessageToConsoleHost>(&json);

    // Assert
    assert_eq!(json, r#"{"type":"running","processId":4711}"#);
    assert_eq!(read.ok(), Some(message));
}

/// Covers DEBUGRUN-147: every number of 32 bits without a sign is taken as the debugger has told it.
#[test]
fn running_when_the_number_is_the_smallest_or_the_largest_should_be_read() {
    for (json, process_id) in [(r#"{"type":"running","processId":0}"#, 0), (r#"{"type":"running","processId":4294967295}"#, u32::MAX)] {
        assert_eq!(serde_json::from_str(json).ok(), Some(MessageToConsoleHost::Running { process_id }), "not taken: {json}");
    }
}

/// Covers DEBUGRUN-147: an unknown field, a field that is missing or there twice, and a number that is none of a process make the message invalid.
#[test]
fn running_when_something_is_wrong_should_not_be_read() {
    for json in [
        r#"{"type":"running","processId":1,"extra":1}"#,
        r#"{"type":"running","processId":1,"exitCode":0}"#,
        r#"{"type":"running","processId":1,"processId":2}"#,
        r#"{"type":"running","process_id":1}"#,
        r#"{"type":"Running","processId":1}"#,
        r#"{"type":"running","processId":-1}"#,
        r#"{"type":"running","processId":4294967296}"#,
        r#"{"type":"running","processId":1.5}"#,
        r#"{"type":"running","processId":"4711"}"#,
        r#"{"type":"running","processId":null}"#,
        r#"{"type":"running"}"#,
    ] {
        assert!(serde_json::from_str::<MessageToConsoleHost>(json).is_err(), "taken: {json}");
    }
}
