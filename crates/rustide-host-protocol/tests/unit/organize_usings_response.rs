//! Unit tests for [`OrganizeUsingsResponse`].

use proptest::{collection, prelude::*, sample::select};

use crate::{DocumentChange, OrganizeUsingsOutcome, OrganizeUsingsResponse, RequestId, UsingsLeftUndone, Utf16Offset};

/// Everything that can be left undone, as it is on the wire.
const LEFT_UNDONE: [(UsingsLeftUndone, &str); 5] = [
    (UsingsLeftUndone::NoProject, r#""noProject""#),
    (UsingsLeftUndone::MissingReferences, r#""missingReferences""#),
    (UsingsLeftUndone::Errors, r#""errors""#),
    (UsingsLeftUndone::OtherProjects, r#""otherProjects""#),
    (UsingsLeftUndone::PreprocessorDirectives, r#""preprocessorDirectives""#),
];

/// Covers USINGS-041.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let edits = vec![DocumentChange { start: Utf16Offset::new(0), end: Utf16Offset::new(14), text: "using System;\n".to_owned() }];
    let left_undone = vec![UsingsLeftUndone::Errors, UsingsLeftUndone::PreprocessorDirectives];
    let cases = [
        (
            OrganizeUsingsOutcome::Organized { edits, removed_count: 2, left_undone: Vec::new() },
            r#"{"kind":"organized","edits":[{"start":0,"end":14,"text":"using System;\n"}],"removedCount":2,"leftUndone":[]}"#,
        ),
        (
            OrganizeUsingsOutcome::Organized { edits: Vec::new(), removed_count: 0, left_undone },
            r#"{"kind":"organized","edits":[],"removedCount":0,"leftUndone":["errors","preprocessorDirectives"]}"#,
        ),
        (OrganizeUsingsOutcome::Cancelled, r#"{"kind":"cancelled"}"#),
        (OrganizeUsingsOutcome::Failed { message: "a directive is broken".to_owned() }, r#"{"kind":"failed","message":"a directive is broken"}"#),
    ];

    for (outcome, expected) in cases {
        let response = OrganizeUsingsResponse { request_id: RequestId::new(9), outcome };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, format!(r#"{{"requestId":9,"outcome":{expected}}}"#));
    }
}

/// Covers USINGS-042.
#[test]
fn serialize_when_given_each_reason_should_write_its_name() {
    for (left_undone, expected) in LEFT_UNDONE {
        // Act
        let json = serde_json::to_string(&left_undone).expect("a reason always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

/// Covers USINGS-041.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("in the response", r#"{"requestId":9,"outcome":{"kind":"cancelled"},"extra":1}"#),
        ("in a failed outcome", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m","extra":1}}"#),
        ("in an organized outcome", r#"{"requestId":9,"outcome":{"kind":"organized","edits":[],"removedCount":0,"leftUndone":[],"extra":1}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<OrganizeUsingsResponse>(json);

        // Assert
        let error = result.expect_err("a response with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

/// Returns a strategy for any outcome of a request to organize using directives.
fn outcome() -> impl Strategy<Value = OrganizeUsingsOutcome> {
    let edit = (0..=u32::MAX, 0..=u32::MAX, "\\PC{0,24}").prop_map(|(start, end, text)| DocumentChange {
        start: Utf16Offset::new(start),
        end: Utf16Offset::new(end),
        text,
    });
    let left_undone = collection::vec(select(&LEFT_UNDONE).prop_map(|(reason, _)| reason), 0..=3);
    prop_oneof![
        (collection::vec(edit, 0..=4), 0..=u32::MAX, left_undone).prop_map(|(edits, removed_count, left_undone)| OrganizeUsingsOutcome::Organized {
            edits,
            removed_count,
            left_undone
        }),
        Just(OrganizeUsingsOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| OrganizeUsingsOutcome::Failed { message }),
    ]
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = OrganizeUsingsResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: OrganizeUsingsResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
