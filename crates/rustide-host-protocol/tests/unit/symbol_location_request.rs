//! Unit tests for [`SymbolLocationRequest`].

use proptest::prelude::*;

use crate::{RequestId, SymbolLocationRequest, SymbolRelation, Utf16Offset};

/// Covers GODEF-010.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        (SymbolRelation::Definition, r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"position":13,"relation":"definition"}"#),
        (SymbolRelation::Base, r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"position":13,"relation":"base"}"#),
        (SymbolRelation::Implementation, r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"position":13,"relation":"implementation"}"#),
    ];

    for (relation, expected) in cases {
        let request = SymbolLocationRequest {
            request_id: RequestId::new(9),
            path: "C:/Sample/Shelf.cs".to_owned(),
            version: 4,
            position: Utf16Offset::new(13),
            relation,
        };

        // Act
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

/// Covers GODEF-010.
#[test]
fn deserialize_when_json_does_not_fit_the_protocol_should_fail() {
    // Arrange
    let cases = [
        ("unknown field", "extra", r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0,"relation":"definition","extra":1}"#),
        ("unknown relation", "resolve", r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0,"relation":"resolve"}"#),
        ("relation in another letter case", "Definition", r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0,"relation":"Definition"}"#),
        ("no request", "requestId", r#"{"path":"C:/a.cs","version":4,"position":0,"relation":"definition"}"#),
        ("no path", "path", r#"{"requestId":9,"version":4,"position":0,"relation":"definition"}"#),
        ("no version", "version", r#"{"requestId":9,"path":"C:/a.cs","position":0,"relation":"definition"}"#),
        ("no position", "position", r#"{"requestId":9,"path":"C:/a.cs","version":4,"relation":"definition"}"#),
        ("no relation", "relation", r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0}"#),
        ("negative position", "-1", r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":-1,"relation":"definition"}"#),
    ];

    for (case, named, json) in cases {
        // Act
        let result = serde_json::from_str::<SymbolLocationRequest>(json);

        // Assert
        let error = result.expect_err("a request that does not fit the protocol must be rejected");
        assert!(error.to_string().contains(named), "case: {case}, unexpected error: {error}");
    }
}

/// Returns a strategy for any relation of a request.
fn relation() -> impl Strategy<Value = SymbolRelation> {
    prop_oneof![Just(SymbolRelation::Definition), Just(SymbolRelation::Base), Just(SymbolRelation::Implementation)]
}

proptest! {
    /// Covers GODEF-010.
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        path in "\\PC{0,32}",
        version in 0..=u64::MAX,
        position in 0..=u32::MAX,
        relation in relation(),
    ) {
        // Arrange
        let request = SymbolLocationRequest { request_id: RequestId::new(request_id), path, version, position: Utf16Offset::new(position), relation };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: SymbolLocationRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
