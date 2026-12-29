//! Unit tests for [`ListPackageFilesResponse`].

use proptest::{collection, prelude::*};

use crate::{
    ListPackageFilesOutcome, ListPackageFilesResponse, MessageFromHost, PackageFailure, PackageFile, PackageMessageLimits, RequestId,
    package_message_check::check_package_message,
};

/// Covers OPTNUGET-012.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    let file = |path: &str, is_machine_wide| PackageFile { path: path.to_owned(), is_machine_wide };
    let cases = [
        (
            ListPackageFilesOutcome::Listed { files: vec![file("D:/Water/nuget.config", false), file("D:/All/Own.Config", true)] },
            concat!(
                r#"{"requestId":3,"outcome":{"kind":"listed","files":["#,
                r#"{"path":"D:/Water/nuget.config","isMachineWide":false},{"path":"D:/All/Own.Config","isMachineWide":true}]}}"#,
            ),
        ),
        (ListPackageFilesOutcome::Cancelled, r#"{"requestId":3,"outcome":{"kind":"cancelled"}}"#),
        (
            ListPackageFilesOutcome::Failed { failure: PackageFailure::Failed { message: "bad file".to_owned() } },
            r#"{"requestId":3,"outcome":{"kind":"failed","failure":{"kind":"failed","message":"bad file"}}}"#,
        ),
    ];
    for (outcome, expected) in cases {
        // Arrange
        let response = ListPackageFilesResponse { request_id: RequestId::new(3), outcome };

        // Act
        let json = serde_json::to_string(&response).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

/// Covers OPTNUGET-012.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<ListPackageFilesResponse>(r#"{"requestId":3,"outcome":{"kind":"cancelled"},"extra":1}"#);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers OPTNUGET-012 and NUGET-065: more files than the limit, an empty path and one that is too long are no message.
#[test]
fn check_package_message_when_files_are_past_a_limit_should_fail() {
    let limit = PackageMessageLimits::CONFIGURATION_FILE_COUNT;
    let cases = [
        ("as many as may be", limit, "D:/nuget.config".to_owned(), true),
        ("one too many", limit + 1, "D:/nuget.config".to_owned(), false),
        ("an empty path", 1, String::new(), false),
        ("a path that is too long", 1, "p".repeat(PackageMessageLimits::PATH_LENGTH + 1), false),
    ];
    for (case, count, path, is_valid) in cases {
        // Arrange
        let outcome = ListPackageFilesOutcome::Listed { files: vec![PackageFile { path, is_machine_wide: false }; count] };
        let message = MessageFromHost::ListPackageFilesResponse(ListPackageFilesResponse { request_id: RequestId::new(1), outcome });

        // Act
        let result = check_package_message(&message);

        // Assert
        assert_eq!(result.is_ok(), is_valid, "case: {case}");
    }
}

proptest! {
    /// Covers OPTNUGET-012.
    #[test]
    fn deserialize_when_given_a_serialized_value_should_return_the_same_value(
        request_id in 0..=u64::MAX,
        files in collection::vec(("\\PC{0,32}", any::<bool>()).prop_map(|(path, is_machine_wide)| PackageFile { path, is_machine_wide }), 0..=4),
    ) {
        // Arrange
        let response = ListPackageFilesResponse { request_id: RequestId::new(request_id), outcome: ListPackageFilesOutcome::Listed { files } };
        let json = serde_json::to_string(&response).expect("a message always serializes");

        // Act
        let round_tripped: ListPackageFilesResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
