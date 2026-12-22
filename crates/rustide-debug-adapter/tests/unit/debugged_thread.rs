//! Unit tests for [`DebuggedThread`].

use crate::{DebuggedThread, DebuggedThreadId};

#[test]
fn deserialize_when_json_is_the_wire_format_should_return_the_thread() {
    // Act
    let thread = serde_json::from_str::<DebuggedThread>(r#"{"id":4242,"name":"Main Thread"}"#);

    // Assert
    assert_eq!(thread.ok(), Some(DebuggedThread { id: DebuggedThreadId::new(4242), name: "Main Thread".to_owned() }));
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<DebuggedThread>(r#"{"id":1,"name":"a","running":true}"#);

    // Assert
    let error = result.expect_err("a thread with an unknown field must be rejected");
    assert!(error.to_string().contains("running"), "unexpected error: {error}");
}
