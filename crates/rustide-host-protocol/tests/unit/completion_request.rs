//! Unit tests for [`CompletionRequest`].

use proptest::prelude::*;

use crate::{CompletionRequest, CompletionTrigger, RequestId, Utf16Offset};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        ("invoked", CompletionTrigger::Invoked, r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"position":13,"trigger":{"kind":"invoked"}}"#),
        (
            "typed",
            CompletionTrigger::Typed { character: '.' },
            r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"position":13,"trigger":{"kind":"typed","character":"."}}"#,
        ),
        (
            "typed outside the basic multilingual plane",
            CompletionTrigger::Typed { character: '𝄞' },
            r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"position":13,"trigger":{"kind":"typed","character":"𝄞"}}"#,
        ),
    ];

    for (case, trigger, expected) in cases {
        let request =
            CompletionRequest { request_id: RequestId::new(9), path: "C:/Sample/Shelf.cs".to_owned(), version: 4, position: Utf16Offset::new(13), trigger };

        // Act
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
    }
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("in the request", r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0,"trigger":{"kind":"invoked"},"extra":1}"#),
        ("in a typed trigger", r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0,"trigger":{"kind":"typed","character":".","extra":1}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<CompletionRequest>(json);

        // Assert
        let error = result.expect_err("a request with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("the position", r#"{"requestId":9,"path":"C:/a.cs","version":4,"trigger":{"kind":"invoked"}}"#, "position"),
        ("the trigger", r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0}"#, "trigger"),
        ("the character of a typed trigger", r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0,"trigger":{"kind":"typed"}}"#, "character"),
    ];

    for (case, json, field) in cases {
        // Act
        let result = serde_json::from_str::<CompletionRequest>(json);

        // Assert
        let error = result.expect_err("a request without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {case}, unexpected error: {error}");
    }
}

#[test]
fn deserialize_when_typed_character_is_not_one_character_should_fail() {
    // Arrange
    let cases = [
        ("empty", r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0,"trigger":{"kind":"typed","character":""}}"#),
        ("two characters", r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0,"trigger":{"kind":"typed","character":"ab"}}"#),
        ("a number", r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0,"trigger":{"kind":"typed","character":46}}"#),
        ("null", r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0,"trigger":{"kind":"typed","character":null}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<CompletionRequest>(json);

        // Assert
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

#[test]
fn deserialize_when_trigger_kind_is_unknown_should_fail() {
    // Act
    let result = serde_json::from_str::<CompletionRequest>(r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0,"trigger":{"kind":"guessed"}}"#);

    // Assert
    let error = result.expect_err("a trigger of an unknown kind must be rejected");
    assert!(error.to_string().contains("guessed"), "unexpected error: {error}");
}

/// Returns a strategy for any completion trigger.
fn trigger() -> impl Strategy<Value = CompletionTrigger> {
    prop_oneof![Just(CompletionTrigger::Invoked), any::<char>().prop_map(|character| CompletionTrigger::Typed { character })]
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        path in "\\PC{0,32}",
        version in 0..=u64::MAX,
        position in 0..=u32::MAX,
        trigger in trigger(),
    ) {
        // Arrange
        let request = CompletionRequest { request_id: RequestId::new(request_id), path, version, position: Utf16Offset::new(position), trigger };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: CompletionRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
