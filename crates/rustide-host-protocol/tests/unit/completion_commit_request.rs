//! Unit tests for [`CompletionCommitRequest`].

use proptest::{option, prelude::*};

use crate::{CompletionCommitRequest, RequestId};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        ("a commit character", Some('.'), r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"entryId":12,"commitCharacter":"."}"#),
        (
            "a commit character outside the basic multilingual plane",
            Some('𝄞'),
            r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"entryId":12,"commitCharacter":"𝄞"}"#,
        ),
        ("no commit character", None, r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"entryId":12,"commitCharacter":null}"#),
    ];

    for (case, commit_character, expected) in cases {
        let request =
            CompletionCommitRequest { request_id: RequestId::new(9), path: "C:/Sample/Shelf.cs".to_owned(), version: 4, entry_id: 12, commit_character };

        // Act
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
    }
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result =
        serde_json::from_str::<CompletionCommitRequest>(r#"{"requestId":9,"path":"C:/a.cs","version":4,"entryId":12,"commitCharacter":null,"extra":1}"#);

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("the version", r#"{"requestId":9,"path":"C:/a.cs","entryId":12,"commitCharacter":null}"#, "version"),
        ("the entry", r#"{"requestId":9,"path":"C:/a.cs","version":4,"commitCharacter":null}"#, "entryId"),
    ];

    for (case, json, field) in cases {
        // Act
        let result = serde_json::from_str::<CompletionCommitRequest>(json);

        // Assert
        let error = result.expect_err("a request without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {case}, unexpected error: {error}");
    }
}

#[test]
fn deserialize_when_commit_character_is_not_one_character_should_fail() {
    // Arrange
    let cases = [
        ("empty", r#"{"requestId":9,"path":"C:/a.cs","version":4,"entryId":12,"commitCharacter":""}"#),
        ("two characters", r#"{"requestId":9,"path":"C:/a.cs","version":4,"entryId":12,"commitCharacter":"ab"}"#),
        ("a number", r#"{"requestId":9,"path":"C:/a.cs","version":4,"entryId":12,"commitCharacter":46}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<CompletionCommitRequest>(json);

        // Assert
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        path in "\\PC{0,32}",
        version in 0..=u64::MAX,
        entry_id in 0..=u32::MAX,
        commit_character in option::of(any::<char>()),
    ) {
        // Arrange
        let request = CompletionCommitRequest { request_id: RequestId::new(request_id), path, version, entry_id, commit_character };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: CompletionCommitRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
