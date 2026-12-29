//! Unit tests for [`PreparePackageChangeRequest`].

use std::num::NonZeroU32;

use proptest::{collection, prelude::*};
use serde_json::{Map, Value, json};

use crate::{OtherProjectChange, PackageChange, PackageIdentity, PackageMessageLimits, PreparePackageChangeRequest, RequestId};

/// The fields that must be there and hold a value.
const REQUIRED_FIELDS: &[&str] = &["requestId", "folder", "projectPath", "restoreFolder", "changes", "maximumPendingBatchCount"];

/// Returns values of every shape, each with its JSON.
fn examples() -> Vec<(PreparePackageChangeRequest, &'static str)> {
    let central = PreparePackageChangeRequest {
        request_id: RequestId::new(3),
        folder: "C:/Water".to_owned(),
        project_path: "C:/Water/Water.csproj".to_owned(),
        restore_folder: "C:/Water/obj".to_owned(),
        changes: vec![PackageChange::Uninstall { package_name: "Pond".to_owned() }],
        maximum_pending_batch_count: NonZeroU32::MIN,
        central_project_paths: vec!["C:/Lake/Lake.csproj".to_owned()],
        other_projects: Vec::new(),
    };
    let central_json = concat!(
        r#"{"requestId":3,"folder":"C:/Water","projectPath":"C:/Water/Water.csproj","restoreFolder":"C:/Water/obj","#,
        r#""changes":[{"kind":"uninstall","packageName":"Pond"}],"maximumPendingBatchCount":1,"centralProjectPaths":["C:/Lake/Lake.csproj"]}"#,
    );
    let several = (
        PreparePackageChangeRequest {
            request_id: RequestId::new(3),
            folder: "C:/Water".to_owned(),
            project_path: "C:/Water/Water.csproj".to_owned(),
            restore_folder: "C:/Water/obj".to_owned(),
            changes: vec![
                PackageChange::Install { package: PackageIdentity { name: "River".to_owned(), version: "1.2.0".to_owned() } },
                PackageChange::Update { package: PackageIdentity { name: "Lake".to_owned(), version: "2.0.0".to_owned() } },
                PackageChange::Uninstall { package_name: "Pond".to_owned() },
            ],
            maximum_pending_batch_count: NonZeroU32::MIN,
            central_project_paths: Vec::new(),
            other_projects: Vec::new(),
        },
        concat!(
            r#"{"requestId":3,"folder":"C:/Water","projectPath":"C:/Water/Water.csproj","restoreFolder":"C:/Water/obj","changes":["#,
            r#"{"kind":"install","package":{"name":"River","version":"1.2.0"}},{"kind":"update","package":{"name":"Lake","version":"2.0.0"}},"#,
            r#"{"kind":"uninstall","packageName":"Pond"}],"maximumPendingBatchCount":1}"#,
        ),
    );
    let of_solution = PreparePackageChangeRequest {
        central_project_paths: Vec::new(),
        other_projects: vec![OtherProjectChange {
            project_path: "C:/Lake/Lake.csproj".to_owned(),
            changes: vec![PackageChange::Uninstall { package_name: "Pond".to_owned() }],
        }],
        ..central.clone()
    };
    let of_solution_json = concat!(
        r#"{"requestId":3,"folder":"C:/Water","projectPath":"C:/Water/Water.csproj","restoreFolder":"C:/Water/obj","#,
        r#""changes":[{"kind":"uninstall","packageName":"Pond"}],"maximumPendingBatchCount":1,"#,
        r#""otherProjects":[{"projectPath":"C:/Lake/Lake.csproj","changes":[{"kind":"uninstall","packageName":"Pond"}]}]}"#,
    );
    vec![several, (central, central_json), (of_solution, of_solution_json)]
}

/// Returns the example whose `otherProjects` hold `others`, or without the field for `None`.
fn json_with_others(others: Option<Value>) -> Value {
    let (_, example) = examples().into_iter().next().expect("there is an example");
    let mut json: Value = serde_json::from_str(example).expect("an example is an object");
    if let (Some(fields), Some(others)) = (json.as_object_mut(), others) {
        fields.insert("otherProjects".to_owned(), others);
    }
    json
}

/// Returns a strategy for values with any texts and numbers.
fn any_value() -> impl Strategy<Value = PreparePackageChangeRequest> {
    let change = prop_oneof![
        ("\\PC{0,32}", "\\PC{0,16}").prop_map(|(name, version)| PackageChange::Install { package: PackageIdentity { name, version } }),
        ("\\PC{0,32}", "\\PC{0,16}").prop_map(|(name, version)| PackageChange::Update { package: PackageIdentity { name, version } }),
        "\\PC{0,32}".prop_map(|package_name| PackageChange::Uninstall { package_name }),
    ];
    let changes = collection::vec(change, 0..=4);
    let other = ("\\PC{0,32}", changes.clone()).prop_map(|(project_path, changes)| OtherProjectChange { project_path, changes });
    let others = (collection::vec("\\PC{0,32}", 0..=2), collection::vec(other, 0..=2));
    (0..=u64::MAX, "\\PC{0,32}", "\\PC{0,32}", "\\PC{0,32}", changes, any::<NonZeroU32>(), others).prop_map(
        |(request_id, folder, project_path, restore_folder, changes, maximum_pending_batch_count, (central_project_paths, other_projects))| {
            PreparePackageChangeRequest {
                request_id: RequestId::new(request_id),
                folder,
                project_path,
                restore_folder,
                changes,
                maximum_pending_batch_count,
                central_project_paths,
                other_projects,
            }
        },
    )
}

/// Covers NUGET-053 and NUGET-063: the fields in their order, and a field that may be `null` is always there.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    for (value, expected) in examples() {
        // Act
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<PreparePackageChangeRequest>(&json).expect("serialized output always deserializes"), value);
    }
}

/// Covers NUGET-053 and NUGET-063.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let (_, example) = examples().into_iter().next().expect("there is an example");
    let json = example.replacen('{', r#"{"extra":1,"#, 1);

    // Act
    let result = serde_json::from_str::<PreparePackageChangeRequest>(&json);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers NUGET-053 and NUGET-063.
#[test]
fn deserialize_when_a_required_field_is_missing_or_null_should_fail() {
    for (_, example) in examples() {
        for field in REQUIRED_FIELDS {
            // Arrange
            let mut without: Map<String, Value> = serde_json::from_str(example).expect("an example is an object");
            let mut with_null = without.clone();
            let removed = without.remove(*field);
            with_null.insert((*field).to_owned(), Value::Null);

            // Act
            let results = [without, with_null].map(|fields| serde_json::from_value::<PreparePackageChangeRequest>(Value::Object(fields)));

            // Assert
            assert!(removed.is_some(), "the example has no field {field}: {example}");
            assert!(results.iter().all(Result::is_err), "field: {field}, unexpected results: {results:?}");
        }
    }
}

/// Covers NUGET-069 and NUGET-098: without other projects the field can be missing or empty, and it is not written.
#[test]
fn deserialize_when_other_projects_are_missing_or_empty_should_have_none() {
    for others in [None, Some(json!([]))] {
        // Act
        let request: PreparePackageChangeRequest = serde_json::from_value(json_with_others(others.clone())).expect("the field is optional");

        // Assert
        assert_eq!(request.other_projects, [], "{others:?}");
        let written = serde_json::to_string(&request).expect("a message always serializes");
        assert!(!written.contains("otherProjects"), "{written}");
    }
}

/// Covers NUGET-063 and NUGET-098: what is no list of projects with their changes makes the whole message none.
#[test]
fn deserialize_when_other_projects_are_malformed_should_fail() {
    // Arrange
    let changes = json!([{ "kind": "uninstall", "packageName": "Pond" }]);
    let path = "C:/Lake/Lake.csproj";
    let cases = [
        ("null for the list", Value::Null),
        ("a project in the place of the list", json!({ "projectPath": path, "changes": changes })),
        ("null for a project", json!([null])),
        ("a path alone", json!([path])),
        ("no path", json!([{ "changes": changes }])),
        ("null for the path", json!([{ "projectPath": null, "changes": changes }])),
        ("no changes", json!([{ "projectPath": path }])),
        ("null for the changes", json!([{ "projectPath": path, "changes": null }])),
        ("an unknown field", json!([{ "projectPath": path, "changes": changes, "extra": 1 }])),
        ("an unknown kind of change", json!([{ "projectPath": path, "changes": [{ "kind": "remove", "packageName": "Pond" }] }])),
    ];
    for (case, others) in cases {
        // Act
        let result = serde_json::from_value::<PreparePackageChangeRequest>(json_with_others(Some(others)));

        // Assert
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

/// Covers NUGET-065 and NUGET-098: as many projects as allowed, and paths that try to do harm, arrive as they were sent, in their order.
#[test]
fn deserialize_when_other_projects_are_many_or_hostile_should_keep_each_as_it_is() {
    // Arrange
    let hostile = [
        String::new(),
        "C:/Lake/../../Windows/Lake.csproj".to_owned(),
        r"\\server\share\Lake.csproj".to_owned(),
        r"\\?\C:\Lake\Lake.csproj".to_owned(),
        "C:/Lake\0/Lake.csproj".to_owned(),
        "C:/\u{202E}Lake/\"Lake\".csproj\r\n{\"type\":\"exit\"}".to_owned(),
        "🌊".repeat(32_767),
    ];
    let many = (0..PackageMessageLimits::CENTRAL_PROJECT_COUNT).map(|number| format!("C:/Lake/{number}.csproj"));
    let change = PackageChange::Uninstall { package_name: "Pond".to_owned() };
    for paths in [hostile.to_vec(), many.collect()] {
        let other_projects: Vec<_> = paths.into_iter().map(|project_path| OtherProjectChange { project_path, changes: vec![change.clone()] }).collect();
        let (example, _) = examples().into_iter().next().expect("there is an example");
        let request = PreparePackageChangeRequest { other_projects, ..example };
        let json = serde_json::to_string(&request).expect("a message always serializes");

        // Act
        let read: PreparePackageChangeRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        assert!(!json.contains(['\n', '\r', '\0']), "a message is one line");
        assert!(read == request, "a path has changed on the way");
    }
}

proptest! {
    /// Covers NUGET-053 and NUGET-063.
    #[test]
    fn deserialize_when_given_a_serialized_value_should_return_the_same_value(value in any_value()) {
        // Arrange
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Act
        let round_tripped: PreparePackageChangeRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, value);
    }
}
