//! Unit tests for [`OrganizeUsingsRequest`].

use proptest::{prelude::*, sample::select};

use crate::{OrganizeUsingsAction, OrganizeUsingsRequest, RequestId};

/// Every action, as it is on the wire.
const ACTIONS: [(OrganizeUsingsAction, &str); 2] = [(OrganizeUsingsAction::Sort, "sort"), (OrganizeUsingsAction::RemoveAndSort, "removeAndSort")];

/// Covers USINGS-040.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    for (action, expected) in ACTIONS {
        // Arrange
        let request = OrganizeUsingsRequest {
            request_id: RequestId::new(9),
            path: "C:/Sample/Shelf.cs".to_owned(),
            version: 4,
            action,
            system_first: true,
            separate_groups: false,
        };

        // Act
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Assert
        let expected_end = r#""systemFirst":true,"separateGroups":false}"#;
        assert_eq!(json, format!(r#"{{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"action":"{expected}",{expected_end}"#));
    }
}

/// Covers USINGS-040.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let json = r#"{"requestId":9,"path":"C:/a.cs","version":4,"action":"sort","systemFirst":true,"separateGroups":false,"extra":1}"#;

    // Act
    let result = serde_json::from_str::<OrganizeUsingsRequest>(json);

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        path in "\\PC{0,32}",
        version in 0..=u64::MAX,
        (action, _) in select(&ACTIONS),
        system_first in any::<bool>(),
        separate_groups in any::<bool>(),
    ) {
        // Arrange
        let request = OrganizeUsingsRequest { request_id: RequestId::new(request_id), path, version, action, system_first, separate_groups };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: OrganizeUsingsRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
