//! Unit tests for [`DumpReadProgressNotification`].

use proptest::prelude::*;

use crate::{DumpReadProgressNotification, RequestId};

/// Covers MEMPROF-113.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let progress = DumpReadProgressNotification { request_id: RequestId::new(3), object_count: 5 };

    // Act
    let json = serde_json::to_string(&progress).expect("a notification always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":3,"objectCount":5}"#);
}

/// Covers MEMPROF-113.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<DumpReadProgressNotification>(r#"{"requestId":3,"objectCount":5,"extra":1}"#);

    // Assert
    let error = result.expect_err("an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

proptest! {
    /// Covers MEMPROF-113.
    #[test]
    fn deserialize_when_given_serialized_progress_should_return_the_same_progress(request_id in 0..=u64::MAX, object_count in 0..=u64::MAX) {
        // Arrange
        let progress = DumpReadProgressNotification { request_id: RequestId::new(request_id), object_count };
        let json = serde_json::to_string(&progress).expect("a notification always serializes");

        // Act
        let round_tripped: DumpReadProgressNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, progress);
    }
}
