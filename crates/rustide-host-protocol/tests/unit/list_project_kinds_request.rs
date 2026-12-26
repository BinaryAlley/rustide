//! Unit tests for [`ListProjectKindsRequest`].

use proptest::{option, prelude::*};

use crate::{ListProjectKindsRequest, RequestId};

/// The JSON of a request with the kinds that the user installed.
const EXAMPLE: &str = r#"{"requestId":3,"folder":"C:/Café/Water","cacheFolder":"C:/Local/kinds","userSettingsFolder":"C:/Home/.templateengine"}"#;

/// Returns the request [`EXAMPLE`] is the JSON of.
fn example() -> ListProjectKindsRequest {
    ListProjectKindsRequest {
        request_id: RequestId::new(3),
        folder: "C:/Café/Water".to_owned(),
        cache_folder: "C:/Local/kinds".to_owned(),
        user_settings_folder: Some("C:/Home/.templateengine".to_owned()),
    }
}

/// Covers NEWPROJ-081: the fields in the order of the table, and a field that may be `null` is always there.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let without_the_user = ListProjectKindsRequest { user_settings_folder: None, ..example() };
    let cases = [
        ("with the user's kinds", example(), EXAMPLE.to_owned()),
        ("without the user's kinds", without_the_user, EXAMPLE.replace(r#""C:/Home/.templateengine""#, "null")),
    ];

    for (case, request, expected) in cases {
        // Act
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
        assert_eq!(serde_json::from_str::<ListProjectKindsRequest>(&json).expect("serialized output always deserializes"), request, "case: {case}");
    }
}

/// Covers NEWPROJ-081.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let json = EXAMPLE.replace(r#""requestId":3"#, r#""requestId":3,"extra":1"#);

    // Act
    let result = serde_json::from_str::<ListProjectKindsRequest>(&json);

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers NEWPROJ-081: each field holds what the table says and nothing else, and none that must have a value is missing.
#[test]
fn deserialize_when_a_field_is_missing_or_has_the_wrong_type_should_fail() {
    // Arrange
    let cases = [
        ("no request id", r#""requestId":3,"#, ""),
        ("a negative request id", r#""requestId":3"#, r#""requestId":-3"#),
        ("no folder", r#""folder":"C:/Café/Water","#, ""),
        ("a folder that is null", r#""folder":"C:/Café/Water""#, r#""folder":null"#),
        ("no cache folder", r#""cacheFolder":"C:/Local/kinds","#, ""),
        ("a cache folder that is a number", r#""cacheFolder":"C:/Local/kinds""#, r#""cacheFolder":1"#),
        ("a list of settings folders", r#""C:/Home/.templateengine""#, r#"["C:/Home/.templateengine"]"#),
    ];

    for (case, from, to) in cases {
        let json = EXAMPLE.replace(from, to);

        // Act
        let result = serde_json::from_str::<ListProjectKindsRequest>(&json);

        // Assert
        assert_ne!(json, EXAMPLE, "case: {case}: the example does not hold what the case changes");
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

proptest! {
    /// Covers NEWPROJ-081.
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        folder in "\\PC{0,32}",
        cache_folder in "\\PC{0,32}",
        user_settings_folder in option::of("\\PC{0,32}"),
    ) {
        // Arrange
        let request = ListProjectKindsRequest { request_id: RequestId::new(request_id), folder, cache_folder, user_settings_folder };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: ListProjectKindsRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
