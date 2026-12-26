//! Unit tests for [`CreateProjectRequest`].

use proptest::{collection, option, prelude::*};

use crate::{ChosenProjectOption, CreateProjectRequest, NewSolution, RequestId};

/// The JSON of a request for a project with a new solution.
const EXAMPLE: &str = concat!(
    r#"{"requestId":3,"cacheFolder":"C:/Local/kinds","userSettingsFolder":"C:/Home/.templateengine","group":"River.Console","language":"C#","#,
    r#""framework":"net11.0","projectName":"River.Gate","projectFolder":"C:/Café/Water/River.Gate","options":[{"name":"NativeAot","value":"true"}],"#,
    r#""solution":{"name":"Water","folder":"C:/Café/Water"}}"#,
);

/// Returns the request [`EXAMPLE`] is the JSON of.
fn example() -> CreateProjectRequest {
    CreateProjectRequest {
        request_id: RequestId::new(3),
        cache_folder: "C:/Local/kinds".to_owned(),
        user_settings_folder: Some("C:/Home/.templateengine".to_owned()),
        group: "River.Console".to_owned(),
        language: Some("C#".to_owned()),
        framework: Some("net11.0".to_owned()),
        project_name: "River.Gate".to_owned(),
        project_folder: "C:/Café/Water/River.Gate".to_owned(),
        options: vec![ChosenProjectOption { name: "NativeAot".to_owned(), value: "true".to_owned() }],
        solution: Some(NewSolution { name: "Water".to_owned(), folder: "C:/Café/Water".to_owned() }),
    }
}

/// Covers NEWPROJ-083: the fields in the order of the table, and a field that may be `null` is always there.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let least = CreateProjectRequest { user_settings_folder: None, language: None, framework: None, options: Vec::new(), solution: None, ..example() };
    let cases = [
        ("everything", example(), EXAMPLE),
        (
            "the least",
            least,
            concat!(
                r#"{"requestId":3,"cacheFolder":"C:/Local/kinds","userSettingsFolder":null,"group":"River.Console","language":null,"framework":null,"#,
                r#""projectName":"River.Gate","projectFolder":"C:/Café/Water/River.Gate","options":[],"solution":null}"#,
            ),
        ),
    ];

    for (case, request, expected) in cases {
        // Act
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
        assert_eq!(serde_json::from_str::<CreateProjectRequest>(&json).expect("serialized output always deserializes"), request, "case: {case}");
    }
}

/// Covers NEWPROJ-083: an unknown field is rejected in the request and in everything it holds.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("the request", r#"{"requestId""#, r#"{"extra":1,"requestId""#),
        ("an option", r#"{"name":"NativeAot""#, r#"{"extra":1,"name":"NativeAot""#),
        ("the solution", r#"{"name":"Water""#, r#"{"extra":1,"name":"Water""#),
    ];

    for (case, from, to) in cases {
        // Act
        let result = serde_json::from_str::<CreateProjectRequest>(&EXAMPLE.replace(from, to));

        // Assert
        let error = result.expect_err("an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

/// Covers NEWPROJ-083: each field holds what the table says and nothing else, and none that must have a value is missing.
#[test]
fn deserialize_when_a_field_is_missing_or_has_the_wrong_type_should_fail() {
    // Arrange
    let cases = [
        ("no request id", r#""requestId":3,"#, ""),
        ("no cache folder", r#""cacheFolder":"C:/Local/kinds","#, ""),
        ("no group", r#""group":"River.Console","#, ""),
        ("a group that is null", r#""group":"River.Console""#, r#""group":null"#),
        ("a framework that is a number", r#""framework":"net11.0""#, r#""framework":11"#),
        ("no project name", r#""projectName":"River.Gate","#, ""),
        ("no project folder", r#""projectFolder":"C:/Café/Water/River.Gate","#, ""),
        ("no options", r#""options":[{"name":"NativeAot","value":"true"}],"#, ""),
        ("options that are an object", r#"[{"name":"NativeAot","value":"true"}]"#, r#"{"NativeAot":"true"}"#),
        ("an option that is null", r#"[{"name":"NativeAot","value":"true"}]"#, "[null]"),
        ("an option without its value", r#","value":"true""#, ""),
        ("a value that is no text", r#""value":"true""#, r#""value":true"#),
        ("a solution without its folder", r#"{"name":"Water","folder":"C:/Café/Water"}"#, r#"{"name":"Water"}"#),
        ("a solution that is a path", r#"{"name":"Water","folder":"C:/Café/Water"}"#, r#""C:/Café/Water""#),
    ];

    for (case, from, to) in cases {
        let json = EXAMPLE.replace(from, to);

        // Act
        let result = serde_json::from_str::<CreateProjectRequest>(&json);

        // Assert
        assert_ne!(json, EXAMPLE, "case: {case}: the example does not hold what the case changes");
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

proptest! {
    /// Covers NEWPROJ-083.
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        (cache_folder, user_settings_folder) in ("\\PC{0,32}", option::of("\\PC{0,32}")),
        (group, language, framework) in ("\\PC{0,16}", option::of("\\PC{0,8}"), option::of("\\PC{0,8}")),
        (project_name, project_folder) in ("\\PC{0,16}", "\\PC{0,32}"),
        options in collection::vec(("\\PC{0,8}", "\\PC{0,8}").prop_map(|(name, value)| ChosenProjectOption { name, value }), 0..=3),
        solution in option::of(("\\PC{0,16}", "\\PC{0,32}").prop_map(|(name, folder)| NewSolution { name, folder })),
    ) {
        // Arrange
        let request_id = RequestId::new(request_id);
        let request = CreateProjectRequest {
            request_id, cache_folder, user_settings_folder, group, language, framework, project_name, project_folder, options, solution,
        };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: CreateProjectRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
