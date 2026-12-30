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

/// Covers SECTX-048: a request without the field, or with an empty list, names no unloaded project, and anything but a list of texts is refused.
#[test]
fn deserialize_when_the_unloaded_projects_are_missing_empty_or_no_list_of_texts_should_take_only_the_first_two() {
    // Arrange
    let json = serde_json::to_string(&request(None, None)).expect("a request always serializes");
    let with_value = |value: &str| json.replace("\"projectPaths\":null", &format!("\"projectPaths\":null,\"unloadedProjectPaths\":{value}"));
    let fitting = [json.clone(), with_value("[]")];
    let others = ["null", r#""C:/a.csproj""#, "1", "{}", "[null]", "[1]", r#"["C:/a.csproj",null]"#, r#"["\ud834.csproj"]"#].map(with_value);

    // Act
    let taken = fitting.map(|line| serde_json::from_str::<BuildSolutionRequest>(&line).map(|request| request.unloaded_project_paths).ok());
    let refused = others.map(|line| (serde_json::from_str::<BuildSolutionRequest>(&line).is_err(), line));

    // Assert
    assert_eq!(taken, [Some(Vec::new()), Some(Vec::new())]);
    assert!(refused.iter().all(|(is_refused, _)| *is_refused), "{refused:?}");
}

/// Covers SECTX-048: the paths arrive as they were sent, also very many, twice the same, and such as no well-behaved caller sends.
#[test]
fn deserialize_when_unloaded_projects_are_many_or_hostile_should_keep_each_as_it_is() {
    // Arrange
    let hostile = ["", "C:/a.csproj", "C:/a.csproj", "relative.csproj", "C:/Shop/../../b.csproj", "a\0b\r\n\"\\\u{2028}\u{202E}.csproj", "é𝄞.csproj"];
    let many = (0..20_000).map(|index| format!("C:/Shop/Project{index}/Project{index}.csproj"));
    let unloaded_project_paths = hostile.into_iter().map(str::to_owned).chain(["a".repeat(1_000_000)]).chain(many).collect();
    let sent = BuildSolutionRequest { unloaded_project_paths, ..request(None, None) };
    let json = serde_json::to_string(&sent).expect("a request always serializes");

    // Act
    let round_tripped = serde_json::from_str::<BuildSolutionRequest>(&json).expect("serialized output always deserializes");

    // Assert
    assert!(!json.contains('\n'), "the message stays one line");
    assert_eq!(round_tripped, sent);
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
