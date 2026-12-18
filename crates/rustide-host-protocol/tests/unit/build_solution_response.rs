//! Unit tests for [`BuildSolutionResponse`].

use crate::{BuildOutcome, BuildSolutionResponse, RequestId};

#[test]
fn serialize_when_called_should_produce_the_wire_format_of_each_outcome() {
    // Arrange
    let cases = [(BuildOutcome::Succeeded, "succeeded"), (BuildOutcome::Failed, "failed"), (BuildOutcome::Cancelled, "cancelled")];

    for (outcome, expected) in cases {
        let response = BuildSolutionResponse {
            request_id: RequestId::new(3),
            outcome,
            succeeded_count: 1,
            failed_count: 2,
            up_to_date_count: 3,
            skipped_count: 4,
            error_count: 5,
            warning_count: 6,
            duration_milliseconds: 12_400,
        };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(
            json,
            format!(
                r#"{{"requestId":3,"outcome":"{expected}","succeededCount":1,"failedCount":2,"upToDateCount":3,"skippedCount":4,"errorCount":5,"warningCount":6,"durationMilliseconds":12400}}"#
            )
        );
        assert_eq!(serde_json::from_str::<BuildSolutionResponse>(&json).expect("serialized output always deserializes"), response);
    }
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<BuildSolutionResponse>(
        r#"{"requestId":3,"outcome":"failed","succeededCount":1,"failedCount":2,"upToDateCount":3,"skippedCount":4,"errorCount":5,"warningCount":6,"durationMilliseconds":1,"extra":1}"#,
    );

    // Assert
    let error = result.expect_err("a response with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}
