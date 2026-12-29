//! Unit tests for [`SearchPackagesRequest`].

use std::num::NonZeroU32;

use proptest::prelude::*;
use serde_json::{Map, Value};

use crate::{RequestId, SearchPackagesRequest};

/// The fields that must be there and hold a value.
const REQUIRED_FIELDS: &[&str] =
    &["requestId", "folder", "sourceName", "text", "shouldIncludePrerelease", "skippedCount", "maximumCount", "maximumWaitMilliseconds"];

/// Returns values of every shape, each with its JSON.
fn examples() -> Vec<(SearchPackagesRequest, &'static str)> {
    vec![(
        SearchPackagesRequest {
            request_id: RequestId::new(3),
            folder: "C:/Water".to_owned(),
            source_name: "nuget.org".to_owned(),
            text: "json \"é\"".to_owned(),
            should_include_prerelease: true,
            skipped_count: 25,
            maximum_count: NonZeroU32::MIN,
            maximum_wait_milliseconds: NonZeroU32::MAX,
        },
        concat!(
            r#"{"requestId":3,"folder":"C:/Water","sourceName":"nuget.org","text":"json \"é\"","shouldIncludePrerelease":true,"#,
            r#""skippedCount":25,"maximumCount":1,"maximumWaitMilliseconds":4294967295}"#,
        ),
    )]
}

/// Returns a strategy for values with any texts and numbers.
fn any_value() -> impl Strategy<Value = SearchPackagesRequest> {
    (0..=u64::MAX, "\\PC{0,32}", "\\PC{0,32}", "\\PC{0,32}", any::<bool>(), 0..=u32::MAX, any::<NonZeroU32>(), any::<NonZeroU32>()).prop_map(
        |(request_id, folder, source_name, text, should_include_prerelease, skipped_count, maximum_count, maximum_wait_milliseconds)| SearchPackagesRequest {
            request_id: RequestId::new(request_id),
            folder,
            source_name,
            text,
            should_include_prerelease,
            skipped_count,
            maximum_count,
            maximum_wait_milliseconds,
        },
    )
}

/// Covers NUGET-047, NUGET-048 and NUGET-063: the fields in their order, and a field that may be `null` is always there.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    for (value, expected) in examples() {
        // Act
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<SearchPackagesRequest>(&json).expect("serialized output always deserializes"), value);
    }
}

/// Covers NUGET-047, NUGET-048 and NUGET-063.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let (_, example) = examples().into_iter().next().expect("there is an example");
    let json = example.replacen('{', r#"{"extra":1,"#, 1);

    // Act
    let result = serde_json::from_str::<SearchPackagesRequest>(&json);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers NUGET-047, NUGET-048 and NUGET-063.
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
            let results = [without, with_null].map(|fields| serde_json::from_value::<SearchPackagesRequest>(Value::Object(fields)));

            // Assert
            assert!(removed.is_some(), "the example has no field {field}: {example}");
            assert!(results.iter().all(Result::is_err), "field: {field}, unexpected results: {results:?}");
        }
    }
}

proptest! {
    /// Covers NUGET-047, NUGET-048 and NUGET-063.
    #[test]
    fn deserialize_when_given_a_serialized_value_should_return_the_same_value(value in any_value()) {
        // Arrange
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Act
        let round_tripped: SearchPackagesRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, value);
    }
}
