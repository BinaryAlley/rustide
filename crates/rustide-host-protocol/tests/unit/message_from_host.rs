//! Unit tests for [`MessageFromHost`].

use crate::{
    BuildOutcome, BuildOutputNotification, BuildProject, BuildSolutionResponse, BuildStartedNotification, CheckPackagesOutcome, CheckPackagesResponse,
    ClassifiedRange, ClassifyOutcome, ClassifyResponse, CompletionCommitOutcome, CompletionCommitResponse, CompletionDescriptionOutcome,
    CompletionDescriptionResponse, CompletionEntry, CompletionEntryKind, CompletionOutcome, CompletionResponse, CountReferencesOutcome,
    CountReferencesResponse, CreateProjectOutcome, CreateProjectResponse, DescribePackageOutcome, DescribePackageResponse, DescribeSymbolOutcome,
    DescribeSymbolResponse, DescriptionPart, DocumentChange, EntryAccessibility, EvaluateProjectsResponse, EvaluationCompletion, HighlightKind,
    HighlightSymbolOutcome, HighlightSymbolResponse, HighlightedRange, HostReadyNotification, LanguageKnowledgeChangedNotification,
    ListInstalledPackagesOutcome, ListInstalledPackagesResponse, ListPackageSourcesOutcome, ListPackageSourcesResponse, ListPackageVersionsOutcome,
    ListPackageVersionsResponse, ListProjectKindsOutcome, ListProjectKindsResponse, MessageFromHost, OpenWorkspaceResponse, OrganizeUsingsOutcome,
    OrganizeUsingsResponse, PreparePackageChangeOutcome, PreparePackageChangeResponse, ProjectBuildFinishedNotification, ProjectBuildOutcome,
    ProjectBuildStartedNotification, ProjectCreationPlannedNotification, ProjectNumber, ReadPackageIconOutcome, ReadPackageIconResponse,
    ReadPackageTextOutcome, ReadPackageTextResponse, RequestId, SearchPackagesOutcome, SearchPackagesResponse, SymbolLocation, SymbolLocationOutcome,
    SymbolLocationResponse, Utf16Offset,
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

/// Covers SYMINFO-040.
#[test]
fn serialize_when_message_is_a_describe_symbol_response_should_name_its_type_and_return_when_read_again() {
    // Arrange
    let message = MessageFromHost::DescribeSymbolResponse(DescribeSymbolResponse {
        request_id: RequestId::new(2),
        outcome: DescribeSymbolOutcome::Described { description: None },
    });

    // Act
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Assert
    assert_eq!(json, r#"{"type":"describeSymbolResponse","body":{"requestId":2,"outcome":{"kind":"described","description":null}}}"#);
    let round_tripped: MessageFromHost = serde_json::from_str(&json).expect("serialized output always deserializes");
    assert_eq!(round_tripped, message);
}

/// Covers SYMHIGH-030.
#[test]
fn serialize_when_message_is_a_highlight_symbol_response_should_name_its_type_and_return_when_read_again() {
    // Arrange
    let message = MessageFromHost::HighlightSymbolResponse(HighlightSymbolResponse {
        request_id: RequestId::new(2),
        outcome: HighlightSymbolOutcome::Completed {
            highlights: vec![HighlightedRange { start: Utf16Offset::new(6), end: Utf16Offset::new(11), kind: HighlightKind::Definition }],
        },
    });

    // Act
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Assert
    assert_eq!(
        json,
        r#"{"type":"highlightSymbolResponse","body":{"requestId":2,"outcome":{"kind":"completed","highlights":[{"start":6,"end":11,"kind":"definition"}]}}}"#
    );
    let round_tripped: MessageFromHost = serde_json::from_str(&json).expect("serialized output always deserializes");
    assert_eq!(round_tripped, message);
}

/// Covers GODEF-010 and GODEF-015.
#[test]
fn serialize_when_message_is_a_symbol_location_response_should_name_its_type_and_return_when_read_again() {
    // Arrange
    let message = MessageFromHost::SymbolLocationResponse(SymbolLocationResponse {
        request_id: RequestId::new(2),
        outcome: SymbolLocationOutcome::Completed {
            symbol: "Shelf".to_owned(),
            locations: vec![SymbolLocation {
                path: "C:/a.cs".to_owned(),
                start_line: 1,
                start_column: 2,
                end_line: 1,
                end_column: 7,
                code: vec![
                    DescriptionPart { text: "class".to_owned(), classification: Some("keyword".to_owned()) },
                    DescriptionPart { text: " ".to_owned(), classification: None },
                    DescriptionPart { text: "Shelf".to_owned(), classification: Some("type.class".to_owned()) },
                ],
            }],
        },
    });

    // Act
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Assert
    assert_eq!(
        json,
        concat!(
            r#"{"type":"symbolLocationResponse","body":{"requestId":2,"outcome":{"kind":"completed","symbol":"Shelf","locations":[{"path":"C:/a.cs","startLine":1,"startColumn":2,"endLine":1,"endColumn":7,"#,
            r#""code":[{"text":"class","classification":"keyword"},{"text":" ","classification":null},{"text":"Shelf","classification":"type.class"}]}]}}}"#,
        )
    );
    let round_tripped: MessageFromHost = serde_json::from_str(&json).expect("serialized output always deserializes");
    assert_eq!(round_tripped, message);
}

/// Covers REFHINT-030.
#[test]
fn serialize_when_message_is_a_count_references_response_should_name_its_type_and_carry_its_body() {
    // Arrange
    let message = MessageFromHost::CountReferencesResponse(CountReferencesResponse {
        request_id: RequestId::new(2),
        outcome: CountReferencesOutcome::Completed { count: Some(3), has_more: false },
    });

    // Act
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Assert
    assert_eq!(json, r#"{"type":"countReferencesResponse","body":{"requestId":2,"outcome":{"kind":"completed","count":3,"hasMore":false}}}"#);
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
            MessageFromHost::LanguageKnowledgeChangedNotification(LanguageKnowledgeChangedNotification {}),
            r#"{"type":"languageKnowledgeChangedNotification","body":{}}"#,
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
        MessageFromHost::CountReferencesResponse(CountReferencesResponse {
            request_id: RequestId::new(3),
            outcome: CountReferencesOutcome::Completed { count: None, has_more: false },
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

#[test]
fn serialize_when_message_is_about_a_build_should_name_its_type() {
    // Arrange
    let project = BuildProject { number: ProjectNumber::new(1), path: "a".to_owned(), configuration: None, platform: None };
    let request_id = RequestId::new(3);
    let cases = [
        (
            MessageFromHost::BuildStartedNotification(BuildStartedNotification {
                request_id,
                configuration: "Debug".to_owned(),
                platform: "x64".to_owned(),
                project_count: 1,
                started_at: String::new(),
            }),
            "buildStartedNotification",
        ),
        (
            MessageFromHost::ProjectBuildStartedNotification(ProjectBuildStartedNotification { request_id, project: project.clone() }),
            "projectBuildStartedNotification",
        ),
        (
            MessageFromHost::BuildOutputNotification(BuildOutputNotification { request_id, omitted_output_count: 0, outputs: Vec::new() }),
            "buildOutputNotification",
        ),
        (
            MessageFromHost::ProjectBuildFinishedNotification(ProjectBuildFinishedNotification {
                request_id,
                project,
                outcome: ProjectBuildOutcome::UpToDate,
                duration_milliseconds: 0,
                is_compiled: false,
            }),
            "projectBuildFinishedNotification",
        ),
        (
            MessageFromHost::BuildSolutionResponse(BuildSolutionResponse {
                request_id,
                outcome: BuildOutcome::Succeeded,
                succeeded_count: 0,
                failed_count: 0,
                up_to_date_count: 1,
                skipped_count: 0,
                error_count: 0,
                warning_count: 0,
                duration_milliseconds: 0,
            }),
            "buildSolutionResponse",
        ),
    ];

    for (build_answer, message_type) in cases {
        // Act
        let json = serde_json::to_string(&build_answer).expect("a message always serializes");

        // Assert
        assert!(json.starts_with(&format!(r#"{{"type":"{message_type}","body":{{"requestId":3,"#)), "unexpected message: {json}");
        assert_eq!(serde_json::from_str::<MessageFromHost>(&json).expect("serialized output always deserializes"), build_answer);
    }
}

/// Covers INHERIT-031.
#[test]
fn serialize_when_message_is_an_inheritance_margin_response_should_name_its_type_and_carry_its_body() {
    // Arrange
    use crate::{InheritanceMarginOutcome, InheritanceMarginResponse};
    let message = MessageFromHost::InheritanceMarginResponse(InheritanceMarginResponse {
        request_id: RequestId::new(2),
        outcome: InheritanceMarginOutcome::Completed { items: Vec::new() },
    });

    // Act
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Assert
    assert_eq!(json, r#"{"type":"inheritanceMarginResponse","body":{"requestId":2,"outcome":{"kind":"completed","items":[]}}}"#);
    let round_tripped: MessageFromHost = serde_json::from_str(&json).expect("serialized output always deserializes");
    assert_eq!(round_tripped, message);
}

/// Covers TESTEXP-123 to TESTEXP-128: the six things the host says about tests are messages from the host, each under its `type`.
#[test]
fn serialize_when_message_is_about_tests_should_name_its_type_and_carry_its_body() {
    // Arrange
    use crate::{
        DiscoverTestsResponse, RunTestsResponse, TestOutputNotification, TestRequestOutcome, TestResultsNotification, TestRunStartedNotification,
        TestsDiscoveredNotification,
    };
    let request_id = RequestId::new(3);
    let cases = [
        (
            MessageFromHost::TestsDiscoveredNotification(TestsDiscoveredNotification {
                request_id,
                project_path: "a.csproj".to_owned(),
                target_framework: "net10.0".to_owned(),
                tests: Vec::new(),
                is_last: true,
            }),
            r#"{"type":"testsDiscoveredNotification","body":{"requestId":3,"projectPath":"a.csproj","targetFramework":"net10.0","tests":[],"isLast":true}}"#,
        ),
        (
            MessageFromHost::TestRunStartedNotification(TestRunStartedNotification { request_id, test_count: 0 }),
            r#"{"type":"testRunStartedNotification","body":{"requestId":3,"testCount":0}}"#,
        ),
        (
            MessageFromHost::TestResultsNotification(TestResultsNotification { request_id, started_test_identifiers: Vec::new(), results: Vec::new() }),
            r#"{"type":"testResultsNotification","body":{"requestId":3,"startedTestIdentifiers":[],"results":[]}}"#,
        ),
        (
            MessageFromHost::TestOutputNotification(TestOutputNotification { request_id, outputs: Vec::new() }),
            r#"{"type":"testOutputNotification","body":{"requestId":3,"outputs":[]}}"#,
        ),
        (
            MessageFromHost::DiscoverTestsResponse(DiscoverTestsResponse {
                request_id,
                outcome: TestRequestOutcome::Completed,
                test_project_count: 0,
                not_built_project_paths: Vec::new(),
                duration_milliseconds: 0,
            }),
            concat!(
                r#"{"type":"discoverTestsResponse","body":{"requestId":3,"outcome":"completed","testProjectCount":0,"notBuiltProjectPaths":[],"#,
                r#""durationMilliseconds":0}}"#,
            ),
        ),
        (
            MessageFromHost::RunTestsResponse(RunTestsResponse {
                request_id,
                outcome: TestRequestOutcome::Cancelled,
                missing_test_count: 0,
                not_built_project_paths: Vec::new(),
                duration_milliseconds: 0,
            }),
            concat!(
                r#"{"type":"runTestsResponse","body":{"requestId":3,"outcome":"cancelled","missingTestCount":0,"notBuiltProjectPaths":[],"#,
                r#""durationMilliseconds":0}}"#,
            ),
        ),
    ];

    for (message, expected) in cases {
        // Act
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<MessageFromHost>(&json).expect("serialized output always deserializes"), message);
    }
}

/// Covers TESTEXP-121 and TESTEXP-122: a request about tests is no message from the host.
#[test]
fn deserialize_when_a_request_about_tests_comes_from_the_host_should_fail() {
    // Arrange
    let cases = [
        ("discoverTestsRequest", r#"{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"projectPaths":null}"#),
        ("runTestsRequest", r#"{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"projects":null}"#),
    ];

    for (message_type, body) in cases {
        let json = format!(r#"{{"type":"{message_type}","body":{body}}}"#);

        // Act
        let result = serde_json::from_str::<MessageFromHost>(&json);

        // Assert
        let error = result.expect_err("a request to the host must be rejected as a message from it");
        assert!(error.to_string().contains(message_type), "case: {message_type}, unexpected error: {error}");
    }
}

/// Covers NEWPROJ-082, NEWPROJ-084 and NEWPROJ-085: how the wire names the messages of a host for projects.
#[test]
fn serialize_when_message_is_about_creating_projects_should_name_its_type_and_carry_its_body() {
    // Arrange
    let request_id = RequestId::new(3);
    let cases = [
        (
            MessageFromHost::ListProjectKindsResponse(ListProjectKindsResponse { request_id, outcome: ListProjectKindsOutcome::Cancelled }),
            r#"{"type":"listProjectKindsResponse","body":{"requestId":3,"outcome":{"kind":"cancelled"}}}"#,
        ),
        (
            MessageFromHost::ProjectCreationPlannedNotification(ProjectCreationPlannedNotification { request_id, files: Vec::new(), folders: Vec::new() }),
            r#"{"type":"projectCreationPlannedNotification","body":{"requestId":3,"files":[],"folders":[]}}"#,
        ),
        (
            MessageFromHost::CreateProjectResponse(CreateProjectResponse { request_id, outcome: CreateProjectOutcome::Cancelled }),
            r#"{"type":"createProjectResponse","body":{"requestId":3,"outcome":{"kind":"cancelled"}}}"#,
        ),
    ];

    for (message, expected) in cases {
        // Act
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<MessageFromHost>(&json).expect("serialized output always deserializes"), message);
    }
}

/// Covers NEWPROJ-081 and NEWPROJ-083: a request about projects is no message from the host.
#[test]
fn deserialize_when_a_request_about_projects_comes_from_the_host_should_fail() {
    // Arrange
    let cases = [
        ("listProjectKindsRequest", r#"{"requestId":3,"folder":"C:/Water","cacheFolder":"C:/Local","userSettingsFolder":null}"#),
        (
            "createProjectRequest",
            concat!(
                r#"{"requestId":3,"cacheFolder":"C:/Local","userSettingsFolder":null,"group":"g","language":null,"framework":null,"projectName":"a","#,
                r#""projectFolder":"C:/a","options":[],"solution":null}"#,
            ),
        ),
    ];

    for (message_type, body) in cases {
        // Act
        let result = serde_json::from_str::<MessageFromHost>(&format!(r#"{{"type":"{message_type}","body":{body}}}"#));

        // Assert
        let error = result.expect_err("a request to the host must be rejected as a message from the host");
        assert!(error.to_string().contains(message_type), "unexpected error: {error}");
    }
}

/// Covers NUGET-063: how the wire names the answers of a host for packages, each of which can end as cancelled.
#[test]
fn serialize_when_message_is_about_packages_should_name_its_type_and_carry_its_body() {
    // Arrange
    let request_id = RequestId::new(3);
    let cases = [
        (
            MessageFromHost::ListPackageSourcesResponse(ListPackageSourcesResponse { request_id, outcome: ListPackageSourcesOutcome::Cancelled }),
            "listPackageSourcesResponse",
        ),
        (MessageFromHost::SearchPackagesResponse(SearchPackagesResponse { request_id, outcome: SearchPackagesOutcome::Cancelled }), "searchPackagesResponse"),
        (
            MessageFromHost::ListInstalledPackagesResponse(ListInstalledPackagesResponse { request_id, outcome: ListInstalledPackagesOutcome::Cancelled }),
            "listInstalledPackagesResponse",
        ),
        (MessageFromHost::CheckPackagesResponse(CheckPackagesResponse { request_id, outcome: CheckPackagesOutcome::Cancelled }), "checkPackagesResponse"),
        (
            MessageFromHost::ListPackageVersionsResponse(ListPackageVersionsResponse { request_id, outcome: ListPackageVersionsOutcome::Cancelled }),
            "listPackageVersionsResponse",
        ),
        (
            MessageFromHost::DescribePackageResponse(DescribePackageResponse { request_id, outcome: DescribePackageOutcome::Cancelled }),
            "describePackageResponse",
        ),
        (
            MessageFromHost::ReadPackageTextResponse(ReadPackageTextResponse { request_id, outcome: ReadPackageTextOutcome::Cancelled }),
            "readPackageTextResponse",
        ),
        (
            MessageFromHost::ReadPackageIconResponse(ReadPackageIconResponse { request_id, outcome: ReadPackageIconOutcome::Cancelled }),
            "readPackageIconResponse",
        ),
        (MessageFromHost::OrganizeUsingsResponse(OrganizeUsingsResponse { request_id, outcome: OrganizeUsingsOutcome::Cancelled }), "organizeUsingsResponse"),
        (
            MessageFromHost::PreparePackageChangeResponse(PreparePackageChangeResponse { request_id, outcome: PreparePackageChangeOutcome::Cancelled }),
            "preparePackageChangeResponse",
        ),
    ];

    for (message, message_type) in cases {
        // Act
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Assert
        assert_eq!(json, format!(r#"{{"type":"{message_type}","body":{{"requestId":3,"outcome":{{"kind":"cancelled"}}}}}}"#));
        assert_eq!(serde_json::from_str::<MessageFromHost>(&json).expect("serialized output always deserializes"), message);
    }
}

/// Covers NUGET-046: several requests are answered at the same time, so each message says which one it is about.
#[test]
fn request_id_when_a_message_is_about_a_request_should_return_it() {
    // Arrange
    let request_id = RequestId::new(3);
    let cases = [
        (MessageFromHost::HostReadyNotification(HostReadyNotification { protocol_version: 1 }), None),
        (MessageFromHost::SearchPackagesResponse(SearchPackagesResponse { request_id, outcome: SearchPackagesOutcome::Cancelled }), Some(request_id)),
        (
            MessageFromHost::ProjectCreationPlannedNotification(ProjectCreationPlannedNotification { request_id, files: Vec::new(), folders: Vec::new() }),
            Some(request_id),
        ),
    ];

    for (message, expected) in cases {
        // Act
        let returned = message.request_id();

        // Assert
        assert_eq!(returned, expected, "message: {message:?}");
    }
}
