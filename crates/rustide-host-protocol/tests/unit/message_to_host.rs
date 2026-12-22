//! Unit tests for [`MessageToHost`].

use std::num::NonZeroU32;

use crate::{
    BuildOutputTakenNotification, BuildSolutionRequest, CancelRequestNotification, ClassifyRequest, CompletionCommitRequest, CompletionDescriptionRequest,
    CompletionRequest, CompletionTrigger, CountReferencesRequest, DescribeSymbolRequest, DocumentChange, DocumentChangedNotification,
    DocumentClosedNotification, DocumentOpenedNotification, EvaluateProjectsRequest, HighlightSymbolRequest, MessageToHost, OpenWorkspaceRequest, RequestId,
    SourceFilesAddedNotification, SymbolLocationRequest, SymbolRelation, Utf16Offset, WorkspaceClosedNotification,
};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let message = MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: RequestId::new(2) });

    // Act
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Assert
    assert_eq!(json, r#"{"type":"cancelRequestNotification","body":{"requestId":2}}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<MessageToHost>(r#"{"type":"cancelRequestNotification","body":{"requestId":2},"extra":1}"#);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_given_serialized_message_should_return_the_same_message() {
    // Arrange
    let message = MessageToHost::EvaluateProjectsRequest(EvaluateProjectsRequest {
        request_id: RequestId::new(1),
        solution_folder: "C:/".to_owned(),
        project_paths: vec!["a.csproj".to_owned()],
        configuration: None,
        platform: None,
    });
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Act
    let round_tripped: MessageToHost = serde_json::from_str(&json).expect("serialized output always deserializes");

    // Assert
    assert_eq!(round_tripped, message);
}

#[test]
fn serialize_when_message_is_about_the_workspace_or_a_document_should_name_its_type_and_carry_its_body() {
    // Arrange
    let cases = [
        (
            MessageToHost::OpenWorkspaceRequest(OpenWorkspaceRequest {
                request_id: RequestId::new(1),
                solution_path: "C:/S.sln".to_owned(),
                configuration: None,
                platform: None,
            }),
            r#"{"type":"openWorkspaceRequest","body":{"requestId":1,"solutionPath":"C:/S.sln"}}"#,
        ),
        (MessageToHost::WorkspaceClosedNotification(WorkspaceClosedNotification {}), r#"{"type":"workspaceClosedNotification","body":{}}"#),
        (
            MessageToHost::DocumentOpenedNotification(DocumentOpenedNotification { path: "C:/a.cs".to_owned(), version: 1, text: "é".to_owned() }),
            r#"{"type":"documentOpenedNotification","body":{"path":"C:/a.cs","version":1,"text":"é"}}"#,
        ),
        (
            MessageToHost::DocumentChangedNotification(DocumentChangedNotification {
                path: "C:/a.cs".to_owned(),
                version: 2,
                changes: vec![DocumentChange { start: Utf16Offset::new(0), end: Utf16Offset::new(1), text: "x".to_owned() }],
            }),
            r#"{"type":"documentChangedNotification","body":{"path":"C:/a.cs","version":2,"changes":[{"start":0,"end":1,"text":"x"}]}}"#,
        ),
        (
            MessageToHost::DocumentClosedNotification(DocumentClosedNotification { path: "C:/a.cs".to_owned() }),
            r#"{"type":"documentClosedNotification","body":{"path":"C:/a.cs"}}"#,
        ),
        (
            MessageToHost::SourceFilesAddedNotification(SourceFilesAddedNotification {
                project_path: "C:/a.csproj".to_owned(),
                paths: vec!["C:/a.cs".to_owned()],
            }),
            r#"{"type":"sourceFilesAddedNotification","body":{"projectPath":"C:/a.csproj","paths":["C:/a.cs"]}}"#,
        ),
        (
            MessageToHost::ClassifyRequest(ClassifyRequest {
                request_id: RequestId::new(3),
                path: "C:/a.cs".to_owned(),
                version: 2,
                start: Utf16Offset::new(0),
                end: Utf16Offset::new(1),
            }),
            r#"{"type":"classifyRequest","body":{"requestId":3,"path":"C:/a.cs","version":2,"start":0,"end":1}}"#,
        ),
    ];

    for (message, expected) in cases {
        // Act
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

/// Covers SYMINFO-040.
#[test]
fn serialize_when_message_is_a_describe_symbol_request_should_name_its_type_and_return_when_read_again() {
    // Arrange
    let message = MessageToHost::DescribeSymbolRequest(DescribeSymbolRequest {
        request_id: RequestId::new(3),
        path: "C:/a.cs".to_owned(),
        version: 2,
        position: Utf16Offset::new(6),
    });

    // Act
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Assert
    assert_eq!(json, r#"{"type":"describeSymbolRequest","body":{"requestId":3,"path":"C:/a.cs","version":2,"position":6}}"#);
    let round_tripped: MessageToHost = serde_json::from_str(&json).expect("serialized output always deserializes");
    assert_eq!(round_tripped, message);
}

/// Covers SYMHIGH-030.
#[test]
fn serialize_when_message_is_a_highlight_symbol_request_should_name_its_type_and_return_when_read_again() {
    // Arrange
    let message = MessageToHost::HighlightSymbolRequest(HighlightSymbolRequest {
        request_id: RequestId::new(3),
        path: "C:/a.cs".to_owned(),
        version: 2,
        position: Utf16Offset::new(6),
    });

    // Act
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Assert
    assert_eq!(json, r#"{"type":"highlightSymbolRequest","body":{"requestId":3,"path":"C:/a.cs","version":2,"position":6}}"#);
    let round_tripped: MessageToHost = serde_json::from_str(&json).expect("serialized output always deserializes");
    assert_eq!(round_tripped, message);
}

/// Covers GODEF-010.
#[test]
fn serialize_when_message_is_a_symbol_location_request_should_name_its_type_and_return_when_read_again() {
    // Arrange
    let message = MessageToHost::SymbolLocationRequest(SymbolLocationRequest {
        request_id: RequestId::new(3),
        path: "C:/a.cs".to_owned(),
        version: 2,
        position: Utf16Offset::new(6),
        relation: SymbolRelation::Implementation,
    });

    // Act
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Assert
    assert_eq!(json, r#"{"type":"symbolLocationRequest","body":{"requestId":3,"path":"C:/a.cs","version":2,"position":6,"relation":"implementation"}}"#);
    let round_tripped: MessageToHost = serde_json::from_str(&json).expect("serialized output always deserializes");
    assert_eq!(round_tripped, message);
}

/// Covers REFHINT-030.
#[test]
fn serialize_when_message_is_a_count_references_request_should_name_its_type_and_carry_its_body() {
    // Arrange
    let message = MessageToHost::CountReferencesRequest(CountReferencesRequest {
        request_id: RequestId::new(3),
        path: "C:/a.cs".to_owned(),
        version: 2,
        position: Utf16Offset::new(6),
        limit: 99,
    });

    // Act
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Assert
    assert_eq!(json, r#"{"type":"countReferencesRequest","body":{"requestId":3,"path":"C:/a.cs","version":2,"position":6,"limit":99}}"#);
}

#[test]
fn deserialize_when_body_misses_a_field_should_fail() {
    // Act
    let result = serde_json::from_str::<MessageToHost>(r#"{"type":"documentOpenedNotification","body":{"path":"C:/a.cs","version":1}}"#);

    // Assert
    let error = result.expect_err("a message whose body misses a field must be rejected");
    assert!(error.to_string().contains("text"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_given_each_serialized_message_should_return_the_same_message() {
    // Arrange
    let messages = [
        MessageToHost::OpenWorkspaceRequest(OpenWorkspaceRequest {
            request_id: RequestId::new(1),
            solution_path: "C:/S.sln".to_owned(),
            configuration: None,
            platform: None,
        }),
        MessageToHost::WorkspaceClosedNotification(WorkspaceClosedNotification {}),
        MessageToHost::DocumentOpenedNotification(DocumentOpenedNotification { path: "C:/a.cs".to_owned(), version: 1, text: "a𝄞".to_owned() }),
        MessageToHost::DocumentChangedNotification(DocumentChangedNotification {
            path: "C:/a.cs".to_owned(),
            version: 2,
            changes: vec![DocumentChange { start: Utf16Offset::new(1), end: Utf16Offset::new(3), text: String::new() }],
        }),
        MessageToHost::DocumentClosedNotification(DocumentClosedNotification { path: "C:/a.cs".to_owned() }),
        MessageToHost::ClassifyRequest(ClassifyRequest {
            request_id: RequestId::new(3),
            path: "C:/a.cs".to_owned(),
            version: 2,
            start: Utf16Offset::new(0),
            end: Utf16Offset::new(1),
        }),
        MessageToHost::CountReferencesRequest(CountReferencesRequest {
            request_id: RequestId::new(4),
            path: "C:/a.cs".to_owned(),
            version: 2,
            position: Utf16Offset::new(0),
            limit: 0,
        }),
    ];

    for message in messages {
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Act
        let round_tripped: MessageToHost = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        assert_eq!(round_tripped, message);
    }
}

#[test]
fn serialize_when_message_is_a_completion_request_should_name_its_type_and_carry_its_body() {
    // Arrange
    let cases = [
        (
            MessageToHost::CompletionRequest(CompletionRequest {
                request_id: RequestId::new(4),
                path: "C:/a.cs".to_owned(),
                version: 2,
                position: Utf16Offset::new(7),
                trigger: CompletionTrigger::Typed { character: '.' },
            }),
            r#"{"type":"completionRequest","body":{"requestId":4,"path":"C:/a.cs","version":2,"position":7,"trigger":{"kind":"typed","character":"."}}}"#,
        ),
        (
            MessageToHost::CompletionDescriptionRequest(CompletionDescriptionRequest {
                request_id: RequestId::new(5),
                path: "C:/a.cs".to_owned(),
                entry_id: 12,
            }),
            r#"{"type":"completionDescriptionRequest","body":{"requestId":5,"path":"C:/a.cs","entryId":12}}"#,
        ),
        (
            MessageToHost::CompletionCommitRequest(CompletionCommitRequest {
                request_id: RequestId::new(6),
                path: "C:/a.cs".to_owned(),
                version: 2,
                entry_id: 12,
                commit_character: None,
            }),
            r#"{"type":"completionCommitRequest","body":{"requestId":6,"path":"C:/a.cs","version":2,"entryId":12,"commitCharacter":null}}"#,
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
fn deserialize_when_given_each_serialized_completion_request_should_return_the_same_message() {
    // Arrange
    let messages = [
        MessageToHost::CompletionRequest(CompletionRequest {
            request_id: RequestId::new(4),
            path: "C:/é𝄞.cs".to_owned(),
            version: 2,
            position: Utf16Offset::new(7),
            trigger: CompletionTrigger::Invoked,
        }),
        MessageToHost::CompletionDescriptionRequest(CompletionDescriptionRequest {
            request_id: RequestId::new(5),
            path: "C:/a.cs".to_owned(),
            entry_id: u32::MAX,
        }),
        MessageToHost::CompletionCommitRequest(CompletionCommitRequest {
            request_id: RequestId::new(6),
            path: "C:/a.cs".to_owned(),
            version: 2,
            entry_id: 0,
            commit_character: Some('𝄞'),
        }),
    ];

    for message in messages {
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Act
        let round_tripped: MessageToHost = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        assert_eq!(round_tripped, message);
    }
}

#[test]
fn serialize_when_message_is_about_a_build_should_name_its_type() {
    // Arrange
    let request_id = RequestId::new(3);
    let cases = [
        (
            MessageToHost::BuildSolutionRequest(BuildSolutionRequest {
                request_id,
                solution_path: "C:/Shop.slnx".to_owned(),
                configuration: None,
                platform: None,
                maximum_parallel_project_count: NonZeroU32::MIN,
                maximum_pending_batch_count: NonZeroU32::MIN,
            }),
            "buildSolutionRequest",
        ),
        (
            MessageToHost::BuildOutputTakenNotification(BuildOutputTakenNotification { request_id, batch_count: NonZeroU32::MIN }),
            "buildOutputTakenNotification",
        ),
    ];

    for (message, message_type) in cases {
        // Act
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Assert
        assert!(json.starts_with(&format!(r#"{{"type":"{message_type}","body":{{"requestId":3,"#)), "unexpected message: {json}");
        assert_eq!(serde_json::from_str::<MessageToHost>(&json).expect("serialized output always deserializes"), message);
    }
}

/// Covers INHERIT-031.
#[test]
fn serialize_when_message_is_an_inheritance_margin_request_should_name_its_type_and_carry_its_body() {
    // Arrange
    use crate::InheritanceMarginRequest;
    let message = MessageToHost::InheritanceMarginRequest(InheritanceMarginRequest {
        request_id: RequestId::new(3),
        path: "C:/a.cs".to_owned(),
        version: 2,
        start: Utf16Offset::new(0),
        end: Utf16Offset::new(52),
        include_global_imports: true,
    });

    // Act
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Assert
    assert_eq!(
        json,
        r#"{"type":"inheritanceMarginRequest","body":{"requestId":3,"path":"C:/a.cs","version":2,"start":0,"end":52,"includeGlobalImports":true}}"#
    );
    let round_tripped: MessageToHost = serde_json::from_str(&json).expect("serialized output always deserializes");
    assert_eq!(round_tripped, message);
}
