//! Unit tests for [`TestsCollectedNotification`].

use proptest::{collection, prelude::*};

use crate::{RequestId, TestOutput, TestOutputSeverity, TestsCollectedNotification};

/// Returns a notification with every field filled in.
fn example() -> TestsCollectedNotification {
    TestsCollectedNotification {
        request_id: RequestId::new(3),
        collector_name: "Counter".to_owned(),
        project_path: "C:/Shop/Shop.Tests/Shop.Tests.csproj".to_owned(),
        target_framework: "net10.0".to_owned(),
        file_paths: vec!["C:/results/7/files/0-counts.json".to_owned()],
        messages: vec![TestOutput { severity: TestOutputSeverity::Warning, text: "one file has no symbols".to_owned() }],
    }
}

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Act
    let json = serde_json::to_string(&example()).expect("a notification always serializes");

    // Assert
    assert_eq!(
        json,
        concat!(
            r#"{"requestId":3,"collectorName":"Counter","projectPath":"C:/Shop/Shop.Tests/Shop.Tests.csproj","targetFramework":"net10.0","#,
            r#""filePaths":["C:/results/7/files/0-counts.json"],"messages":[{"severity":"warning","text":"one file has no symbols"}]}"#,
        )
    );
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let json = serde_json::to_string(&example()).expect("a notification always serializes").replacen("{\"requestId\"", "{\"extra\":1,\"requestId\"", 1);

    // Act
    let result = serde_json::from_str::<TestsCollectedNotification>(&json);

    // Assert
    let error = result.expect_err("a notification with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(
        request_id in 0..=u64::MAX,
        texts in ("\\PC{0,16}", "\\PC{0,32}", "\\PC{0,16}"),
        file_paths in collection::vec("\\PC{0,32}", 0..=3),
        said in collection::vec("\\PC{0,32}", 0..=3),
    ) {
        // Arrange
        let (collector_name, project_path, target_framework) = texts;
        let messages = said.into_iter().map(|text| TestOutput { severity: TestOutputSeverity::Error, text }).collect();
        let notification =
            TestsCollectedNotification { request_id: RequestId::new(request_id), collector_name, project_path, target_framework, file_paths, messages };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: TestsCollectedNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
