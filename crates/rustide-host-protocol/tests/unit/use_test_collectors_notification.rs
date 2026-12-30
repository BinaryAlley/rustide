//! Unit tests for [`UseTestCollectorsNotification`].

use proptest::{collection, option, prelude::*};

use crate::{RequestId, TestCollector, TestCollectorSetting, UseTestCollectorsNotification};

/// Returns a notification with every field filled in.
fn example() -> UseTestCollectorsNotification {
    UseTestCollectorsNotification {
        request_id: RequestId::new(3),
        collectors: vec![TestCollector {
            name: "Counter".to_owned(),
            in_process_type_name: "Counting.InProcess".to_owned(),
            assembly_path: "C:/tools/net8.0/counting.dll".to_owned(),
            dotnet_framework_assembly_path: Some("C:/tools/netstandard2.0/counting.dll".to_owned()),
            settings: vec![TestCollectorSetting { name: "Format".to_owned(), value: "json".to_owned() }],
            files_folder: "C:/results/7/files".to_owned(),
            kept_folder: "C:/results/7/kept".to_owned(),
            kept_assembly_names: vec!["Shop.Core".to_owned()],
        }],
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
            r#"{"requestId":3,"collectors":[{"name":"Counter","inProcessTypeName":"Counting.InProcess","assemblyPath":"C:/tools/net8.0/counting.dll","#,
            r#""dotnetFrameworkAssemblyPath":"C:/tools/netstandard2.0/counting.dll","settings":[{"name":"Format","value":"json"}],"#,
            r#""filesFolder":"C:/results/7/files","keptFolder":"C:/results/7/kept","keptAssemblyNames":["Shop.Core"]}]}"#,
        )
    );
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let json = serde_json::to_string(&example()).expect("a notification always serializes");
    let cases = [
        ("on the notification", json.replacen("{\"requestId\"", "{\"extra\":1,\"requestId\"", 1)),
        ("on a collector", json.replacen("[{\"name\"", "[{\"extra\":1,\"name\"", 1)),
        ("on a setting", json.replacen("\"value\"", "\"extra\":1,\"value\"", 1)),
    ];

    for (case, changed) in cases {
        // Act
        let result = serde_json::from_str::<UseTestCollectorsNotification>(&changed);

        // Assert
        let error = result.expect_err("a notification with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

/// Returns a strategy for a collector.
fn collector() -> impl Strategy<Value = TestCollector> {
    let texts = ("\\PC{0,16}", "\\PC{0,16}", "\\PC{0,16}", option::of("\\PC{0,16}"), "\\PC{0,16}", "\\PC{0,16}");
    let lists = (collection::vec(("\\PC{0,8}", "\\PC{0,16}"), 0..=3), collection::vec("\\PC{0,16}", 0..=3));
    (texts, lists).prop_map(|((name, in_process_type_name, assembly_path, framework, files_folder, kept_folder), (settings, kept_assembly_names))| {
        TestCollector {
            name,
            in_process_type_name,
            assembly_path,
            dotnet_framework_assembly_path: framework,
            settings: settings.into_iter().map(|(setting, value)| TestCollectorSetting { name: setting, value }).collect(),
            files_folder,
            kept_folder,
            kept_assembly_names,
        }
    })
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(
        request_id in 0..=u64::MAX,
        collectors in collection::vec(collector(), 0..=2),
    ) {
        // Arrange
        let notification = UseTestCollectorsNotification { request_id: RequestId::new(request_id), collectors };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: UseTestCollectorsNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
