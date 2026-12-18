//! Unit tests for [`ProjectBuildFinishedNotification`].

use crate::{BuildProject, ProjectBuildFinishedNotification, ProjectBuildOutcome, ProjectNumber, RequestId, SkipReason};

#[test]
fn serialize_when_called_should_produce_the_wire_format_of_each_outcome() {
    // Arrange
    let cases = [
        (ProjectBuildOutcome::Succeeded, r#"{"kind":"succeeded"}"#),
        (ProjectBuildOutcome::Failed, r#"{"kind":"failed"}"#),
        (ProjectBuildOutcome::UpToDate, r#"{"kind":"upToDate"}"#),
        (
            ProjectBuildOutcome::Skipped { reason: SkipReason::DependencyFailed { project_path: "C:/Core.csproj".to_owned() } },
            r#"{"kind":"skipped","reason":{"kind":"dependencyFailed","projectPath":"C:/Core.csproj"}}"#,
        ),
        (ProjectBuildOutcome::Skipped { reason: SkipReason::NotInConfiguration }, r#"{"kind":"skipped","reason":{"kind":"notInConfiguration"}}"#),
    ];

    for (outcome, expected) in cases {
        let notification = ProjectBuildFinishedNotification {
            request_id: RequestId::new(3),
            project: BuildProject { number: ProjectNumber::new(2), path: "C:/Web.csproj".to_owned(), configuration: None, platform: None },
            outcome,
            duration_milliseconds: 1_250,
            is_compiled: true,
        };

        // Act
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Assert
        assert_eq!(
            json,
            format!(
                r#"{{"requestId":3,"project":{{"number":2,"path":"C:/Web.csproj","configuration":null,"platform":null}},"outcome":{expected},"durationMilliseconds":1250,"isCompiled":true}}"#
            )
        );
        assert_eq!(serde_json::from_str::<ProjectBuildFinishedNotification>(&json).expect("serialized output always deserializes"), notification);
    }
}

#[test]
fn deserialize_when_json_has_an_unknown_field_or_kind_should_fail() {
    // Arrange
    let with_outcome = |outcome: &str, more: &str| {
        format!(
            r#"{{"requestId":3,"project":{{"number":2,"path":"a","configuration":null,"platform":null}},"outcome":{outcome},"durationMilliseconds":1,"isCompiled":false{more}}}"#
        )
    };
    let cases = [
        ("on the notification", with_outcome(r#"{"kind":"failed"}"#, r#","extra":1"#)),
        ("on the reason", with_outcome(r#"{"kind":"skipped","reason":{"kind":"dependencyFailed","projectPath":"a","extra":1}}"#, "")),
        ("an unknown outcome", with_outcome(r#"{"kind":"extra"}"#, "")),
        ("an unknown reason", with_outcome(r#"{"kind":"skipped","reason":{"kind":"extra"}}"#, "")),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<ProjectBuildFinishedNotification>(&json);

        // Assert
        let error = result.expect_err("a notification the protocol does not define must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}
