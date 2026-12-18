//! Unit tests for [`BuildOutputTakenNotification`].

use std::num::NonZeroU32;

use crate::{BuildOutputTakenNotification, RequestId};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let notification = BuildOutputTakenNotification { request_id: RequestId::new(3), batch_count: NonZeroU32::MIN };

    // Act
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":3,"batchCount":1}"#);
    assert_eq!(serde_json::from_str::<BuildOutputTakenNotification>(&json).expect("serialized output always deserializes"), notification);
}

#[test]
fn deserialize_when_json_does_not_fit_should_name_the_problem() {
    // Arrange
    let cases = [
        ("an unknown field", r#"{"requestId":3,"batchCount":1,"extra":1}"#, "extra"),
        ("no batch", r#"{"requestId":3,"batchCount":0}"#, "nonzero"),
        ("a missing field", r#"{"requestId":3}"#, "batchCount"),
    ];

    for (case, json, named) in cases {
        // Act
        let result = serde_json::from_str::<BuildOutputTakenNotification>(json);

        // Assert
        let error = result.expect_err("a notification that does not fit must be rejected");
        assert!(error.to_string().contains(named), "case: {case}, unexpected error: {error}");
    }
}
