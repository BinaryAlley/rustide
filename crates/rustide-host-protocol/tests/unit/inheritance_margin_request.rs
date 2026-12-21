//! Unit tests for [`InheritanceMarginRequest`].

use proptest::prelude::*;

use crate::{InheritanceMarginRequest, RequestId, Utf16Offset};

/// Covers INHERIT-031.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let request = InheritanceMarginRequest {
        request_id: RequestId::new(9),
        path: "C:/Sample/Shelf.cs".to_owned(),
        version: 4,
        start: Utf16Offset::new(10),
        end: Utf16Offset::new(152),
        include_global_imports: true,
    };

    // Act
    let json = serde_json::to_string(&request).expect("a request always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"start":10,"end":152,"includeGlobalImports":true}"#);
}

/// Covers INHERIT-031.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<InheritanceMarginRequest>(
        r#"{"requestId":9,"path":"C:/a.cs","version":4,"start":0,"end":1,"includeGlobalImports":false,"extra":1}"#,
    );

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers INHERIT-031.
#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("requestId", r#"{"path":"C:/a.cs","version":4,"start":0,"end":1,"includeGlobalImports":true}"#),
        ("path", r#"{"requestId":9,"version":4,"start":0,"end":1,"includeGlobalImports":true}"#),
        ("version", r#"{"requestId":9,"path":"C:/a.cs","start":0,"end":1,"includeGlobalImports":true}"#),
        ("start", r#"{"requestId":9,"path":"C:/a.cs","version":4,"end":1,"includeGlobalImports":true}"#),
        ("end", r#"{"requestId":9,"path":"C:/a.cs","version":4,"start":0,"includeGlobalImports":true}"#),
        ("includeGlobalImports", r#"{"requestId":9,"path":"C:/a.cs","version":4,"start":0,"end":1}"#),
    ];

    for (field, json) in cases {
        // Act
        let result = serde_json::from_str::<InheritanceMarginRequest>(json);

        // Assert
        let error = result.expect_err("a request without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {field}, unexpected error: {error}");
    }
}

proptest! {
    /// Covers INHERIT-031.
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        path in "\\PC{0,32}",
        version in 0..=u64::MAX,
        start in 0..=u32::MAX,
        end in 0..=u32::MAX,
        include_global_imports in any::<bool>(),
    ) {
        // Arrange
        let request = InheritanceMarginRequest {
            request_id: RequestId::new(request_id),
            path,
            version,
            start: Utf16Offset::new(start),
            end: Utf16Offset::new(end),
            include_global_imports,
        };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: InheritanceMarginRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
