//! Unit tests for [`OpenWorkspaceRequest`].

use proptest::prelude::*;

use crate::{OpenWorkspaceRequest, RequestId};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let request = OpenWorkspaceRequest {
        request_id: RequestId::new(4),
        solution_path: "C:/Solutions/Sample/Sample.slnx".to_owned(),
        configuration: None,
        platform: None,
        unloaded_project_paths: Vec::new(),
    };

    // Act
    let json = serde_json::to_string(&request).expect("a request always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":4,"solutionPath":"C:/Solutions/Sample/Sample.slnx"}"#);
}

/// Covers SECTX-058.
#[test]
fn serialize_when_projects_are_unloaded_should_name_them_in_the_wire_format() {
    // Arrange
    let request = OpenWorkspaceRequest {
        request_id: RequestId::new(4),
        solution_path: "C:/Shop/Shop.slnx".to_owned(),
        configuration: None,
        platform: None,
        unloaded_project_paths: vec!["C:/Shop/Core/Core.csproj".to_owned()],
    };

    // Act
    let json = serde_json::to_string(&request).expect("a request always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":4,"solutionPath":"C:/Shop/Shop.slnx","unloadedProjectPaths":["C:/Shop/Core/Core.csproj"]}"#);
    assert_eq!(serde_json::from_str::<OpenWorkspaceRequest>(&json).expect("serialized output always deserializes"), request);
}

/// Covers SECTX-058: a request without the field, or with an empty list, names no unloaded project.
#[test]
fn deserialize_when_no_project_is_unloaded_should_name_none() {
    for field in ["", r#","unloadedProjectPaths":[]"#] {
        // Act
        let request = serde_json::from_str::<OpenWorkspaceRequest>(&format!(r#"{{"requestId":4,"solutionPath":"C:/a.sln"{field}}}"#));

        // Assert
        assert_eq!(request.expect("the field can be left out").unloaded_project_paths, Vec::<String>::new(), "case: {field}");
    }
}

/// Covers SECTX-058: anything but a list of texts is refused.
#[test]
fn deserialize_when_the_unloaded_projects_are_no_list_of_texts_should_fail() {
    for value in ["null", r#""C:/a.csproj""#, "1", "{}", "[null]", "[1]", r#"["C:/a.csproj",null]"#, r#"["\ud834.csproj"]"#] {
        // Act
        let result = serde_json::from_str::<OpenWorkspaceRequest>(&format!(r#"{{"requestId":4,"solutionPath":"C:/a.sln","unloadedProjectPaths":{value}}}"#));

        // Assert
        assert!(result.is_err(), "case: {value}: {result:?}");
    }
}

/// Covers SECTX-058: the paths arrive as they were sent, also very many, twice the same, and such as no well-behaved caller sends.
#[test]
fn deserialize_when_unloaded_projects_are_many_or_hostile_should_keep_each_as_it_is() {
    // Arrange
    let hostile = ["", "C:/a.csproj", "C:/a.csproj", "relative.csproj", "C:/Shop/../../b.csproj", "a\0b\r\n\"\\\u{2028}\u{202E}.csproj", "é𝄞.csproj"];
    let long = "a".repeat(1_000_000);
    let many = (0..20_000).map(|index| format!("C:/Shop/Project{index}/Project{index}.csproj"));
    let request = OpenWorkspaceRequest {
        request_id: RequestId::new(4),
        solution_path: "C:/Shop/Shop.slnx".to_owned(),
        configuration: None,
        platform: None,
        unloaded_project_paths: hostile.into_iter().map(str::to_owned).chain([long]).chain(many).collect(),
    };
    let json = serde_json::to_string(&request).expect("a request always serializes");

    // Act
    let round_tripped = serde_json::from_str::<OpenWorkspaceRequest>(&json).expect("serialized output always deserializes");

    // Assert
    assert!(!json.contains('\n'), "the message stays one line");
    assert_eq!(round_tripped, request);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<OpenWorkspaceRequest>(r#"{"requestId":4,"solutionPath":"C:/a.sln","extra":1}"#);

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Act
    let result = serde_json::from_str::<OpenWorkspaceRequest>(r#"{"requestId":4}"#);

    // Assert
    let error = result.expect_err("a request without its solution path must be rejected");
    assert!(error.to_string().contains("solutionPath"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(request_id in 0..=u64::MAX, solution_path in "\\PC{0,64}") {
        // Arrange
        let request = OpenWorkspaceRequest { request_id: RequestId::new(request_id), solution_path, configuration: None, platform: None, unloaded_project_paths: Vec::new() };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: OpenWorkspaceRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}

#[test]
fn serialize_when_configuration_is_given_should_include_it_in_the_wire_format() {
    // Arrange
    let request = OpenWorkspaceRequest {
        request_id: RequestId::new(6),
        solution_path: "C:/Sample.slnx".to_owned(),
        configuration: Some("Debug".to_owned()),
        platform: Some("Any CPU".to_owned()),
        unloaded_project_paths: Vec::new(),
    };

    // Act
    let json = serde_json::to_string(&request).expect("a request always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":6,"solutionPath":"C:/Sample.slnx","configuration":"Debug","platform":"Any CPU"}"#);
}
