//! Unit tests for [`MessageToHost`].

use std::num::NonZeroU32;

use crate::{
    BuildOutputTakenNotification, BuildSolutionRequest, BuildTask, CancelRequestNotification, ClassifyRequest, CompletionCommitRequest,
    CompletionDescriptionRequest, CompletionRequest, CompletionTrigger, CountReferencesRequest, CreateProjectRequest, DescribeSymbolRequest, DocumentChange,
    DocumentChangedNotification, DocumentClosedNotification, DocumentOpenedNotification, EvaluateProjectsRequest, HighlightSymbolRequest,
    ListProjectKindsRequest, MessageFromHost, MessageToHost, OpenWorkspaceRequest, RequestId, RestoreChoice, SourceFilesAddedNotification,
    SourceFilesChangedNotification, SymbolLocationRequest, SymbolRelation, Utf16Offset, WorkspaceClosedNotification,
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
        solution_path: "C:/S.sln".to_owned(),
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
                unloaded_project_paths: Vec::new(),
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
            MessageToHost::SourceFilesChangedNotification(SourceFilesChangedNotification { paths: vec!["C:/a.cs".to_owned(), "C:/b.cs".to_owned()] }),
            r#"{"type":"sourceFilesChangedNotification","body":{"paths":["C:/a.cs","C:/b.cs"]}}"#,
        ),
        (
            MessageToHost::ClassifyRequest(ClassifyRequest {
                request_id: RequestId::new(3),
                path: "C:/a.cs".to_owned(),
                version: 2,
                start: Utf16Offset::new(0),
                end: Utf16Offset::new(1),
                colorize_regular_expressions: true,
                colorize_json: true,
            }),
            r#"{"type":"classifyRequest","body":{"requestId":3,"path":"C:/a.cs","version":2,"start":0,"end":1,"colorizeRegularExpressions":true,"colorizeJson":true}}"#,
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
            unloaded_project_paths: Vec::new(),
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
            colorize_regular_expressions: true,
            colorize_json: true,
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
                input: None,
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
            input: None,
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
                restore: RestoreChoice::Run,
                task: BuildTask::Build,
                project_paths: None,
                unloaded_project_paths: Vec::new(),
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

/// Covers TESTEXP-121 and TESTEXP-122: the two requests about tests are messages to the host, each under its `type`.
#[test]
fn serialize_when_message_is_a_request_about_tests_should_name_its_type_and_carry_its_body() {
    // Arrange
    use crate::{DiscoverTestsRequest, RunTestsRequest, TestProjectSelection};
    let cases = [
        (
            MessageToHost::DiscoverTestsRequest(DiscoverTestsRequest {
                request_id: RequestId::new(3),
                solution_path: "C:/Shop/Shop.slnx".to_owned(),
                configuration: None,
                platform: None,
                project_paths: None,
            }),
            concat!(
                r#"{"type":"discoverTestsRequest","body":{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"#,
                r#""projectPaths":null}}"#,
            ),
        ),
        (
            MessageToHost::RunTestsRequest(RunTestsRequest {
                request_id: RequestId::new(3),
                solution_path: "C:/Shop/Shop.slnx".to_owned(),
                configuration: Some("Debug".to_owned()),
                platform: None,
                projects: Some(vec![TestProjectSelection { project_path: "a.csproj".to_owned(), target_framework: None, test_identifiers: None }]),
            }),
            concat!(
                r#"{"type":"runTestsRequest","body":{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":"Debug","platform":null,"#,
                r#""projects":[{"projectPath":"a.csproj","targetFramework":null,"testIdentifiers":null}]}}"#,
            ),
        ),
    ];

    for (message, expected) in cases {
        // Act
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<MessageToHost>(&json).expect("serialized output always deserializes"), message);
    }
}

/// Covers TESTEXP-129: the notification that cancels any request names a request about tests by its identifier and by nothing else.
#[test]
fn serialize_when_a_request_about_tests_is_cancelled_should_name_only_its_identifier() {
    // Arrange
    use crate::{DiscoverTestsRequest, RunTestsRequest};
    let discover = DiscoverTestsRequest {
        request_id: RequestId::new(41),
        solution_path: "C:/Shop/Shop.slnx".to_owned(),
        configuration: None,
        platform: None,
        project_paths: None,
    };
    let run =
        RunTestsRequest { request_id: RequestId::new(42), solution_path: "C:/Shop/Shop.slnx".to_owned(), configuration: None, platform: None, projects: None };
    let cases = [
        (discover.request_id, r#"{"type":"cancelRequestNotification","body":{"requestId":41}}"#),
        (run.request_id, r#"{"type":"cancelRequestNotification","body":{"requestId":42}}"#),
    ];

    for (request_id, expected) in cases {
        let message = MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id });

        // Act
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

/// Covers TESTEXP-123 to TESTEXP-128: what the host says about tests is no message to the host.
#[test]
fn deserialize_when_a_message_about_tests_comes_from_the_host_should_fail() {
    // Arrange
    let cases = [
        ("testsDiscoveredNotification", r#"{"requestId":3,"projectPath":"a.csproj","targetFramework":"net10.0","tests":[],"isLast":true}"#),
        ("testRunStartedNotification", r#"{"requestId":3,"testCount":0}"#),
        ("testResultsNotification", r#"{"requestId":3,"startedTestIdentifiers":[],"results":[]}"#),
        ("testOutputNotification", r#"{"requestId":3,"outputs":[]}"#),
        ("discoverTestsResponse", r#"{"requestId":3,"outcome":"completed","testProjectCount":0,"notBuiltProjectPaths":[],"durationMilliseconds":0}"#),
        ("runTestsResponse", r#"{"requestId":3,"outcome":"completed","missingTestCount":0,"notBuiltProjectPaths":[],"durationMilliseconds":0}"#),
    ];

    for (message_type, body) in cases {
        let json = format!(r#"{{"type":"{message_type}","body":{body}}}"#);

        // Act
        let result = serde_json::from_str::<MessageToHost>(&json);

        // Assert
        let error = result.expect_err("a message of the host must be rejected as a message to it");
        assert!(error.to_string().contains(message_type), "case: {message_type}, unexpected error: {error}");
    }
}

/// Covers SYNTAX-092.
#[test]
fn serialize_when_message_is_an_unnecessary_code_request_should_name_its_type_and_return_when_read_again() {
    // Arrange
    use crate::UnnecessaryCodeRequest;
    let message = MessageToHost::UnnecessaryCodeRequest(UnnecessaryCodeRequest { request_id: RequestId::new(3), path: "C:/a.cs".to_owned(), version: 2 });

    // Act
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Assert
    assert_eq!(json, r#"{"type":"unnecessaryCodeRequest","body":{"requestId":3,"path":"C:/a.cs","version":2}}"#);
    let round_tripped: MessageToHost = serde_json::from_str(&json).expect("serialized output always deserializes");
    assert_eq!(round_tripped, message);
}

/// Covers NEWPROJ-081 and NEWPROJ-083: how the wire names the requests to a host for projects.
#[test]
fn serialize_when_message_is_a_request_about_projects_should_name_its_type_and_carry_its_body() {
    // Arrange
    let request_id = RequestId::new(3);
    let cases = [
        (
            MessageToHost::ListProjectKindsRequest(ListProjectKindsRequest {
                request_id,
                folder: "C:/Water".to_owned(),
                cache_folder: "C:/Local".to_owned(),
                user_settings_folder: None,
            }),
            r#"{"type":"listProjectKindsRequest","body":{"requestId":3,"folder":"C:/Water","cacheFolder":"C:/Local","userSettingsFolder":null}}"#,
        ),
        (
            MessageToHost::CreateProjectRequest(CreateProjectRequest {
                request_id,
                cache_folder: "C:/Local".to_owned(),
                user_settings_folder: None,
                group: "g".to_owned(),
                language: None,
                framework: None,
                project_name: "a".to_owned(),
                project_folder: "C:/a".to_owned(),
                options: Vec::new(),
                solution: None,
            }),
            concat!(
                r#"{"type":"createProjectRequest","body":{"requestId":3,"cacheFolder":"C:/Local","userSettingsFolder":null,"group":"g","language":null,"#,
                r#""framework":null,"projectName":"a","projectFolder":"C:/a","options":[],"solution":null}}"#,
            ),
        ),
    ];

    for (message, expected) in cases {
        // Act
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<MessageToHost>(&json).expect("serialized output always deserializes"), message);
    }
}

/// Covers NUGET-063: how the wire names the requests to a host for packages, and that none of them is a message from the host.
#[test]
fn deserialize_when_message_is_a_request_about_packages_should_know_its_type_and_write_it_the_same_way() {
    // Arrange
    let cases = [
        ("listPackageSourcesRequest", r#"{"requestId":3,"folder":"C:/Water"}"#),
        (
            "searchPackagesRequest",
            r#"{"requestId":3,"folder":"C:/Water","sourceName":"Own","text":"","shouldIncludePrerelease":false,"skippedCount":0,"maximumCount":1,"maximumWaitMilliseconds":1}"#,
        ),
        ("listInstalledPackagesRequest", r#"{"requestId":3,"folder":"C:/Water","projectPath":"C:/a.csproj","restoreFolder":"C:/obj"}"#),
        ("checkPackagesRequest", r#"{"requestId":3,"folder":"C:/Water","sourceName":"Own","packages":[],"maximumWaitMilliseconds":1}"#),
        (
            "listPackageVersionsRequest",
            r#"{"requestId":3,"folder":"C:/Water","sourceName":"Own","packageName":"River","shouldIncludePrerelease":false,"maximumWaitMilliseconds":1}"#,
        ),
        (
            "describePackageRequest",
            r#"{"requestId":3,"folder":"C:/Water","sourceName":null,"package":{"name":"River","version":"1.2.0"},"maximumWaitMilliseconds":1}"#,
        ),
        (
            "readPackageTextRequest",
            r#"{"requestId":3,"folder":"C:/Water","sourceName":null,"package":{"name":"River","version":"1.2.0"},"text":"readme","maximumWaitMilliseconds":1}"#,
        ),
        (
            "readPackageIconRequest",
            r#"{"requestId":3,"folder":"C:/Water","sourceName":null,"package":{"name":"River","version":"1.2.0"},"maximumWaitMilliseconds":1}"#,
        ),
        (
            "preparePackageChangeRequest",
            r#"{"requestId":3,"folder":"C:/Water","projectPath":"C:/a.csproj","restoreFolder":"C:/obj","changes":[],"maximumPendingBatchCount":1}"#,
        ),
    ];

    for (message_type, body) in cases {
        let json = format!(r#"{{"type":"{message_type}","body":{body}}}"#);

        // Act
        let message = serde_json::from_str::<MessageToHost>(&json).expect("the request is one to the host");

        // Assert
        assert_eq!(serde_json::to_string(&message).expect("a message always serializes"), json);
        let error = serde_json::from_str::<MessageFromHost>(&json).expect_err("a request is no message from the host");
        assert!(error.to_string().contains(message_type), "unexpected error: {error}");
    }
}
