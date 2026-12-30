//! Unit tests for [`BuildSolutionRequest`].

use std::num::NonZeroU32;

use crate::{BuildSolutionRequest, BuildTask, RequestId, RestoreChoice};

/// Returns a request whose optional fields are `configuration` and `platform`.
fn request(configuration: Option<&str>, platform: Option<&str>) -> BuildSolutionRequest {
    BuildSolutionRequest {
        request_id: RequestId::new(3),
        solution_path: "C:/Shop/Shop.slnx".to_owned(),
        configuration: configuration.map(str::to_owned),
        platform: platform.map(str::to_owned),
        maximum_parallel_project_count: NonZeroU32::MAX,
        maximum_pending_batch_count: NonZeroU32::MIN,
        restore: RestoreChoice::Only,
        task: BuildTask::Build,
        project_paths: None,
        unloaded_project_paths: Vec::new(),
    }
}

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let chosen = ["C:/Shop/Shop.Core/Shop.Core.csproj".to_owned(), "C:/Shop/Shop.Web/Shop.Web.csproj".to_owned()].to_vec();
    let cases = [
        (
            "a rebuild of two projects",
            BuildSolutionRequest { task: BuildTask::Rebuild, project_paths: Some(chosen), ..request(None, None) },
            r#"{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"maximumParallelProjectCount":4294967295,"maximumPendingBatchCount":1,"restore":"only","task":"rebuild","projectPaths":["C:/Shop/Shop.Core/Shop.Core.csproj","C:/Shop/Shop.Web/Shop.Web.csproj"]}"#,
        ),
        (
            "the solution's default",
            request(None, None),
            r#"{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"maximumParallelProjectCount":4294967295,"maximumPendingBatchCount":1,"restore":"only","task":"build","projectPaths":null}"#,
        ),
        (
            "an unloaded project",
            BuildSolutionRequest { unloaded_project_paths: vec!["C:/Shop/Old/Old.csproj".to_owned()], ..request(None, None) },
            r#"{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"maximumParallelProjectCount":4294967295,"maximumPendingBatchCount":1,"restore":"only","task":"build","projectPaths":null,"unloadedProjectPaths":["C:/Shop/Old/Old.csproj"]}"#,
        ),
        (
            "a chosen pair",
            request(Some("Release"), Some("Any CPU")),
            r#"{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":"Release","platform":"Any CPU","maximumParallelProjectCount":4294967295,"maximumPendingBatchCount":1,"restore":"only","task":"build","projectPaths":null}"#,
        ),
    ];

    for (case, request, expected) in cases {
        // Act
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
        assert_eq!(serde_json::from_str::<BuildSolutionRequest>(&json).expect("serialized output always deserializes"), request, "case: {case}");
    }
}

#[test]
fn deserialize_when_json_does_not_fit_should_name_the_problem() {
    // Arrange
    let valid_json = serde_json::to_string(&request(None, None)).expect("a request always serializes");
    let cases = [
        ("an unknown field", valid_json.replace("{\"requestId\"", "{\"extra\":1,\"requestId\""), "extra"),
        ("no project at a time", valid_json.replace("4294967295", "0"), "nonzero"),
        ("another choice about the packages", valid_json.replace("\"only\"", "\"sometimes\""), "sometimes"),
        ("no choice about the packages", valid_json.replace(",\"restore\":\"only\"", ""), "restore"),
        ("another task", valid_json.replace("\"build\"", "\"publish\""), "publish"),
        ("no task", valid_json.replace(",\"task\":\"build\"", ""), "task"),
        ("no pending batch", valid_json.replace("\"maximumPendingBatchCount\":1", "\"maximumPendingBatchCount\":0"), "nonzero"),
    ];

    for (case, json, named) in cases {
        // Act
        let result = serde_json::from_str::<BuildSolutionRequest>(&json);

        // Assert
        let error = result.expect_err("a request that does not fit must be rejected");
        assert!(error.to_string().contains(named), "case: {case}, unexpected error: {error}");
    }
}
