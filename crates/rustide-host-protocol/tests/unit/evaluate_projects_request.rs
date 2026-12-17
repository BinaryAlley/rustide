//! Unit tests for [`EvaluateProjectsRequest`].

use proptest::{collection, prelude::*};

use crate::{EvaluateProjectsRequest, RequestId};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let request = EvaluateProjectsRequest {
        request_id: RequestId::new(3),
        solution_folder: "C:/Solutions/Sample".to_owned(),
        project_paths: vec!["C:/Solutions/Sample/Sample.App/Sample.App.csproj".to_owned()],
    };

    // Act
    let json = serde_json::to_string(&request).expect("a request always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":3,"solutionFolder":"C:/Solutions/Sample","projectPaths":["C:/Solutions/Sample/Sample.App/Sample.App.csproj"]}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<EvaluateProjectsRequest>(r#"{"requestId":3,"solutionFolder":"C:/","projectPaths":[],"extra":1}"#);

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        solution_folder in "\\PC{0,32}",
        project_paths in collection::vec("\\PC{0,32}", 0..=4),
    ) {
        // Arrange
        let request = EvaluateProjectsRequest { request_id: RequestId::new(request_id), solution_folder, project_paths };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: EvaluateProjectsRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
