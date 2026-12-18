//! Unit tests for [`MessageFromHost`].

use crate::{
    ClassifiedRange, ClassifyOutcome, ClassifyResponse, CompletionCommitOutcome, CompletionCommitResponse, CompletionDescriptionOutcome,
    CompletionDescriptionResponse, CompletionEntry, CompletionEntryKind, CompletionOutcome, CompletionResponse, DescriptionPart, DocumentChange,
    EntryAccessibility, EvaluateProjectsResponse, EvaluationCompletion, HostReadyNotification, MessageFromHost, OpenWorkspaceResponse, RequestId, Utf16Offset,
};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let message = MessageFromHost::HostReadyNotification(HostReadyNotification { protocol_version: 1 });

    // Act
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Assert
    assert_eq!(json, r#"{"type":"hostReadyNotification","body":{"protocolVersion":1}}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<MessageFromHost>(r#"{"type":"hostReadyNotification","body":{"protocolVersion":1},"extra":1}"#);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_given_serialized_message_should_return_the_same_message() {
    // Arrange
    let message =
        MessageFromHost::EvaluateProjectsResponse(EvaluateProjectsResponse { request_id: RequestId::new(8), completion: EvaluationCompletion::Cancelled });
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Act
    let round_tripped: MessageFromHost = serde_json::from_str(&json).expect("serialized output always deserializes");

    // Assert
    assert_eq!(round_tripped, message);
}

#[test]
fn serialize_when_message_answers_a_workspace_or_classify_request_should_name_its_type_and_carry_its_body() {
    // Arrange
    let cases = [
        (
            MessageFromHost::OpenWorkspaceResponse(OpenWorkspaceResponse { request_id: RequestId::new(1), completion: EvaluationCompletion::Completed }),
            r#"{"type":"openWorkspaceResponse","body":{"requestId":1,"completion":{"kind":"completed"}}}"#,
        ),
        (
            MessageFromHost::ClassifyResponse(ClassifyResponse {
                request_id: RequestId::new(2),
                outcome: ClassifyOutcome::Classified {
                    ranges: vec![ClassifiedRange { start: Utf16Offset::new(0), length: 5, classification: "keyword".to_owned() }],
                },
            }),
            r#"{"type":"classifyResponse","body":{"requestId":2,"outcome":{"kind":"classified","ranges":[{"start":0,"length":5,"classification":"keyword"}]}}}"#,
        ),
    ];

    for (message, expected) in cases {
        // Act
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

#[test]
fn deserialize_when_given_each_serialized_answer_should_return_the_same_message() {
    // Arrange
    let messages = [
        MessageFromHost::OpenWorkspaceResponse(OpenWorkspaceResponse {
            request_id: RequestId::new(1),
            completion: EvaluationCompletion::Failed { message: "é".to_owned() },
        }),
        MessageFromHost::ClassifyResponse(ClassifyResponse { request_id: RequestId::new(2), outcome: ClassifyOutcome::Failed { message: "m".to_owned() } }),
    ];

    for message in messages {
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Act
        let round_tripped: MessageFromHost = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        assert_eq!(round_tripped, message);
    }
}

#[test]
fn serialize_when_message_answers_a_completion_request_should_name_its_type_and_carry_its_body() {
    // Arrange
    let cases = [
        (
            MessageFromHost::CompletionResponse(CompletionResponse { request_id: RequestId::new(4), outcome: CompletionOutcome::Cancelled }),
            r#"{"type":"completionResponse","body":{"requestId":4,"outcome":{"kind":"cancelled"}}}"#,
        ),
        (
            MessageFromHost::CompletionDescriptionResponse(CompletionDescriptionResponse {
                request_id: RequestId::new(5),
                outcome: CompletionDescriptionOutcome::Described {
                    parts: vec![DescriptionPart { text: "void".to_owned(), classification: Some("keyword".to_owned()) }],
                },
            }),
            r#"{"type":"completionDescriptionResponse","body":{"requestId":5,"outcome":{"kind":"described","parts":[{"text":"void","classification":"keyword"}]}}}"#,
        ),
        (
            MessageFromHost::CompletionCommitResponse(CompletionCommitResponse {
                request_id: RequestId::new(6),
                outcome: CompletionCommitOutcome::Failed { message: "m".to_owned() },
            }),
            r#"{"type":"completionCommitResponse","body":{"requestId":6,"outcome":{"kind":"failed","message":"m"}}}"#,
        ),
    ];

    for (message, expected) in cases {
        // Act
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

#[test]
fn deserialize_when_given_each_serialized_completion_answer_should_return_the_same_message() {
    // Arrange
    let entry = CompletionEntry {
        id: 3,
        display_text: "é𝄞".to_owned(),
        display_suffix: String::new(),
        secondary_text: String::new(),
        filter_text: "é𝄞".to_owned(),
        sort_text: "é𝄞".to_owned(),
        kind: CompletionEntryKind::LocalOrParameter,
        accessibility: EntryAccessibility::Public,
        is_from_unimported_namespace: false,
        is_preselected: false,
        insertion_text: Some("é𝄞".to_owned()),
    };
    let messages = [
        MessageFromHost::CompletionResponse(CompletionResponse {
            request_id: RequestId::new(4),
            outcome: CompletionOutcome::Completed {
                start: Utf16Offset::new(1),
                end: Utf16Offset::new(4),
                entries: vec![entry],
                is_suggestion_mode_required: true,
            },
        }),
        MessageFromHost::CompletionDescriptionResponse(CompletionDescriptionResponse {
            request_id: RequestId::new(5),
            outcome: CompletionDescriptionOutcome::Cancelled,
        }),
        MessageFromHost::CompletionCommitResponse(CompletionCommitResponse {
            request_id: RequestId::new(6),
            outcome: CompletionCommitOutcome::Committed {
                edits: vec![DocumentChange { start: Utf16Offset::new(0), end: Utf16Offset::new(2), text: "𝄞".to_owned() }],
                caret: None,
            },
        }),
    ];

    for message in messages {
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Act
        let round_tripped: MessageFromHost = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        assert_eq!(round_tripped, message);
    }
}
