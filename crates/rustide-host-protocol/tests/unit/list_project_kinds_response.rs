//! Unit tests for [`ListProjectKindsResponse`].

use proptest::{option, prelude::*};

use crate::{ListProjectKindsOutcome, ListProjectKindsResponse, OfferedProjectKind, RequestId};

/// Returns a response with `outcome`.
fn response(outcome: ListProjectKindsOutcome) -> ListProjectKindsResponse {
    ListProjectKindsResponse { request_id: RequestId::new(3), outcome }
}

/// Covers NEWPROJ-082: the four ways a request can end, with their fields in the order of the table.
#[test]
fn serialize_when_called_should_produce_the_wire_format_of_each_outcome() {
    // Arrange
    let kind = OfferedProjectKind {
        group: "River.Gate".to_owned(),
        language: None,
        short_names: vec!["gate".to_owned()],
        name: "Gate".to_owned(),
        description: None,
        labels: Vec::new(),
        suggested_name: None,
        editions: Vec::new(),
    };
    let cases = [
        (
            ListProjectKindsOutcome::Listed { sdk_version: "11.0.101".to_owned(), kinds: vec![kind], left_out_kind_count: 2 },
            concat!(
                r#"{"kind":"listed","sdkVersion":"11.0.101","kinds":[{"group":"River.Gate","language":null,"shortNames":["gate"],"name":"Gate","#,
                r#""description":null,"labels":[],"suggestedName":null,"editions":[]}],"leftOutKindCount":2}"#,
            ),
        ),
        (
            ListProjectKindsOutcome::NoSdk { requested_version: Some("99.0.100".to_owned()), global_json_path: Some("C:/Water/global.json".to_owned()) },
            r#"{"kind":"noSdk","requestedVersion":"99.0.100","globalJsonPath":"C:/Water/global.json"}"#,
        ),
        (
            ListProjectKindsOutcome::NoSdk { requested_version: None, global_json_path: None },
            r#"{"kind":"noSdk","requestedVersion":null,"globalJsonPath":null}"#,
        ),
        (
            ListProjectKindsOutcome::SdkBroughtAlong { global_json_path: "C:/Water/global.json".to_owned() },
            r#"{"kind":"sdkBroughtAlong","globalJsonPath":"C:/Water/global.json"}"#,
        ),
        (ListProjectKindsOutcome::Cancelled, r#"{"kind":"cancelled"}"#),
        (ListProjectKindsOutcome::Failed { message: "no kinds: é𝄞".to_owned() }, r#"{"kind":"failed","message":"no kinds: é𝄞"}"#),
    ];

    for (outcome, expected) in cases {
        let response = response(outcome);

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, format!(r#"{{"requestId":3,"outcome":{expected}}}"#));
        assert_eq!(serde_json::from_str::<ListProjectKindsResponse>(&json).expect("serialized output always deserializes"), response);
    }
}

/// Covers NEWPROJ-082: what the table does not list is rejected.
#[test]
fn deserialize_when_json_is_not_of_the_protocol_should_fail() {
    // Arrange
    let cases = [
        ("an unknown field", r#"{"requestId":3,"outcome":{"kind":"cancelled"},"extra":1}"#),
        ("no request id", r#"{"outcome":{"kind":"cancelled"}}"#),
        ("no outcome", r#"{"requestId":3}"#),
        ("an outcome that is a text", r#"{"requestId":3,"outcome":"cancelled"}"#),
        ("an outcome without its kind", r#"{"requestId":3,"outcome":{"message":"m"}}"#),
        ("an unknown outcome", r#"{"requestId":3,"outcome":{"kind":"completed"}}"#),
        ("an outcome in other letters", r#"{"requestId":3,"outcome":{"kind":"Cancelled"}}"#),
        ("a failure without its message", r#"{"requestId":3,"outcome":{"kind":"failed"}}"#),
        ("a failure with an unknown field", r#"{"requestId":3,"outcome":{"kind":"failed","message":"m","extra":1}}"#),
        ("a list without its version", r#"{"requestId":3,"outcome":{"kind":"listed","kinds":[],"leftOutKindCount":0}}"#),
        ("a list without its kinds", r#"{"requestId":3,"outcome":{"kind":"listed","sdkVersion":"11","leftOutKindCount":0}}"#),
        ("a list without the number left out", r#"{"requestId":3,"outcome":{"kind":"listed","sdkVersion":"11","kinds":[]}}"#),
        ("a negative number left out", r#"{"requestId":3,"outcome":{"kind":"listed","sdkVersion":"11","kinds":[],"leftOutKindCount":-1}}"#),
        ("a kind that is null", r#"{"requestId":3,"outcome":{"kind":"listed","sdkVersion":"11","kinds":[null],"leftOutKindCount":0}}"#),
        ("a version that is a number", r#"{"requestId":3,"outcome":{"kind":"noSdk","requestedVersion":11,"globalJsonPath":null}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<ListProjectKindsResponse>(json);

        // Assert
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

/// Returns a strategy for the ways a request can end. The kinds have a round trip of their own.
fn outcome() -> impl Strategy<Value = ListProjectKindsOutcome> {
    prop_oneof![
        ("\\PC{0,16}", 0..=u32::MAX).prop_map(|(sdk_version, left_out_kind_count)| ListProjectKindsOutcome::Listed {
            sdk_version,
            kinds: Vec::new(),
            left_out_kind_count
        }),
        (option::of("\\PC{0,16}"), option::of("\\PC{0,32}"))
            .prop_map(|(requested_version, global_json_path)| ListProjectKindsOutcome::NoSdk { requested_version, global_json_path }),
        "\\PC{0,32}".prop_map(|global_json_path| ListProjectKindsOutcome::SdkBroughtAlong { global_json_path }),
        Just(ListProjectKindsOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| ListProjectKindsOutcome::Failed { message }),
    ]
}

proptest! {
    /// Covers NEWPROJ-082.
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = ListProjectKindsResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: ListProjectKindsResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
