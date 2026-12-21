//! Unit tests for [`InheritanceMarginResponse`].

use proptest::{collection, prelude::*};

use crate::{
    CompletionEntryKind, InheritanceMarginItem, InheritanceMarginOutcome, InheritanceMarginResponse, InheritanceRelationship, InheritanceTarget, RequestId,
};

/// Returns a target with a source place, of `relationship` and `name`.
fn target(relationship: InheritanceRelationship, name: &str, kind: CompletionEntryKind) -> InheritanceTarget {
    InheritanceTarget { relationship, name: name.to_owned(), kind, path: Some("C:/Sample/Models.cs".to_owned()), line: Some(12), column: Some(18) }
}

/// Covers INHERIT-031.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        (
            "completed",
            InheritanceMarginOutcome::Completed {
                items: vec![
                    InheritanceMarginItem {
                        line: 28,
                        name: "Artist".to_owned(),
                        kind: CompletionEntryKind::Class,
                        title: None,
                        targets: vec![target(InheritanceRelationship::BaseType, "AggregateRoot<ArtistId>", CompletionEntryKind::Class)],
                    },
                    InheritanceMarginItem {
                        line: 1,
                        name: "Global using directives".to_owned(),
                        kind: CompletionEntryKind::Namespace,
                        title: Some("Global using directives".to_owned()),
                        targets: vec![InheritanceTarget {
                            relationship: InheritanceRelationship::InheritedImport,
                            name: "System".to_owned(),
                            kind: CompletionEntryKind::Namespace,
                            path: None,
                            line: None,
                            column: None,
                        }],
                    },
                ],
            },
            r#"{"requestId":9,"outcome":{"kind":"completed","items":[{"line":28,"name":"Artist","kind":"class","title":null,"targets":[{"relationship":"baseType","name":"AggregateRoot<ArtistId>","kind":"class","path":"C:/Sample/Models.cs","line":12,"column":18}]},{"line":1,"name":"Global using directives","kind":"namespace","title":"Global using directives","targets":[{"relationship":"inheritedImport","name":"System","kind":"namespace","path":null,"line":null,"column":null}]}]}}"#,
        ),
        ("completed with no items", InheritanceMarginOutcome::Completed { items: Vec::new() }, r#"{"requestId":9,"outcome":{"kind":"completed","items":[]}}"#),
        ("cancelled", InheritanceMarginOutcome::Cancelled, r#"{"requestId":9,"outcome":{"kind":"cancelled"}}"#),
        (
            "failed",
            InheritanceMarginOutcome::Failed { message: "no compilation".to_owned() },
            r#"{"requestId":9,"outcome":{"kind":"failed","message":"no compilation"}}"#,
        ),
    ];

    for (case, outcome, expected) in cases {
        let response = InheritanceMarginResponse { request_id: RequestId::new(9), outcome };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
    }
}

/// Covers INHERIT-031.
#[test]
fn serialize_when_each_relationship_is_used_should_name_it_in_camel_case() {
    // Arrange
    let relationships = [
        (InheritanceRelationship::ImplementedInterface, "implementedInterface"),
        (InheritanceRelationship::BaseType, "baseType"),
        (InheritanceRelationship::DerivedType, "derivedType"),
        (InheritanceRelationship::InheritedInterface, "inheritedInterface"),
        (InheritanceRelationship::ImplementingType, "implementingType"),
        (InheritanceRelationship::ImplementedMember, "implementedMember"),
        (InheritanceRelationship::OverriddenMember, "overriddenMember"),
        (InheritanceRelationship::OverridingMember, "overridingMember"),
        (InheritanceRelationship::ImplementingMember, "implementingMember"),
        (InheritanceRelationship::InheritedImport, "inheritedImport"),
    ];

    for (relationship, expected) in relationships {
        // Act
        let json = serde_json::to_value(relationship).expect("a relationship always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

/// Responses that do not fit the protocol, each with the name its error must mention (INHERIT-031).
const DOES_NOT_FIT: &[(&str, &str, &str)] = &[
    ("unknown field in the response", "extra", r#"{"requestId":9,"outcome":{"kind":"cancelled"},"extra":1}"#),
    ("unknown field in a completed outcome", "extra", r#"{"requestId":9,"outcome":{"kind":"completed","items":[],"extra":1}}"#),
    (
        "unknown field in an item",
        "extra",
        r#"{"requestId":9,"outcome":{"kind":"completed","items":[{"line":1,"name":"A","kind":"class","title":null,"targets":[],"extra":1}]}}"#,
    ),
    (
        "unknown field in a target",
        "extra",
        r#"{"requestId":9,"outcome":{"kind":"completed","items":[{"line":1,"name":"A","kind":"class","title":null,"targets":[{"relationship":"baseType","name":"B","kind":"class","path":null,"line":null,"column":null,"extra":1}]}]}}"#,
    ),
    ("unknown outcome", "done", r#"{"requestId":9,"outcome":{"kind":"done"}}"#),
    (
        "unknown relationship",
        "guessed",
        r#"{"requestId":9,"outcome":{"kind":"completed","items":[{"line":1,"name":"A","kind":"class","title":null,"targets":[{"relationship":"guessed","name":"B","kind":"class","path":null,"line":null,"column":null}]}]}}"#,
    ),
    (
        "unknown kind",
        "guessed",
        r#"{"requestId":9,"outcome":{"kind":"completed","items":[{"line":1,"name":"A","kind":"class","title":null,"targets":[{"relationship":"baseType","name":"B","kind":"guessed","path":null,"line":null,"column":null}]}]}}"#,
    ),
    ("no request", "requestId", r#"{"outcome":{"kind":"cancelled"}}"#),
    ("no outcome", "outcome", r#"{"requestId":9}"#),
    ("no items", "items", r#"{"requestId":9,"outcome":{"kind":"completed"}}"#),
    ("no line of an item", "line", r#"{"requestId":9,"outcome":{"kind":"completed","items":[{"name":"A","title":null,"targets":[]}]}}"#),
    ("no name of an item", "name", r#"{"requestId":9,"outcome":{"kind":"completed","items":[{"line":1,"kind":"class","title":null,"targets":[]}]}}"#),
    ("no targets of an item", "targets", r#"{"requestId":9,"outcome":{"kind":"completed","items":[{"line":1,"name":"A","kind":"class","title":null}]}}"#),
    (
        "no relationship of a target",
        "relationship",
        r#"{"requestId":9,"outcome":{"kind":"completed","items":[{"line":1,"name":"A","kind":"class","title":null,"targets":[{"name":"B","kind":"class","path":null,"line":null,"column":null}]}]}}"#,
    ),
    (
        "no name of a target",
        "name",
        r#"{"requestId":9,"outcome":{"kind":"completed","items":[{"line":1,"name":"A","kind":"class","title":null,"targets":[{"relationship":"baseType","kind":"class","path":null,"line":null,"column":null}]}]}}"#,
    ),
    (
        "no kind of a target",
        "kind",
        r#"{"requestId":9,"outcome":{"kind":"completed","items":[{"line":1,"name":"A","kind":"class","title":null,"targets":[{"relationship":"baseType","name":"B","path":null,"line":null,"column":null}]}]}}"#,
    ),
    (
        "negative line of an item",
        "-1",
        r#"{"requestId":9,"outcome":{"kind":"completed","items":[{"line":-1,"name":"A","kind":"class","title":null,"targets":[]}]}}"#,
    ),
    (
        "line of a target past 32 bits",
        "4294967296",
        r#"{"requestId":9,"outcome":{"kind":"completed","items":[{"line":1,"name":"A","kind":"class","title":null,"targets":[{"relationship":"baseType","name":"B","kind":"class","path":null,"line":4294967296,"column":null}]}]}}"#,
    ),
];

/// Covers INHERIT-031.
#[test]
fn deserialize_when_json_does_not_fit_the_protocol_should_fail() {
    for &(case, named, json) in DOES_NOT_FIT {
        // Act
        let result = serde_json::from_str::<InheritanceMarginResponse>(json);

        // Assert
        let error = result.expect_err("a response that does not fit the protocol must be rejected");
        assert!(error.to_string().contains(named), "case: {case}, unexpected error: {error}");
    }
}

/// Returns a strategy for any relationship.
fn relationship() -> impl Strategy<Value = InheritanceRelationship> {
    prop_oneof![
        Just(InheritanceRelationship::ImplementedInterface),
        Just(InheritanceRelationship::BaseType),
        Just(InheritanceRelationship::DerivedType),
        Just(InheritanceRelationship::InheritedInterface),
        Just(InheritanceRelationship::ImplementingType),
        Just(InheritanceRelationship::ImplementedMember),
        Just(InheritanceRelationship::OverriddenMember),
        Just(InheritanceRelationship::OverridingMember),
        Just(InheritanceRelationship::ImplementingMember),
        Just(InheritanceRelationship::InheritedImport),
    ]
}

/// Returns a strategy for any completion entry kind.
fn entry_kind() -> impl Strategy<Value = CompletionEntryKind> {
    prop_oneof![
        Just(CompletionEntryKind::Namespace),
        Just(CompletionEntryKind::Class),
        Just(CompletionEntryKind::Structure),
        Just(CompletionEntryKind::Interface),
        Just(CompletionEntryKind::Enum),
        Just(CompletionEntryKind::Delegate),
        Just(CompletionEntryKind::Constant),
        Just(CompletionEntryKind::Field),
        Just(CompletionEntryKind::Event),
        Just(CompletionEntryKind::Property),
        Just(CompletionEntryKind::Method),
        Just(CompletionEntryKind::ExtensionMethod),
        Just(CompletionEntryKind::LocalOrParameter),
        Just(CompletionEntryKind::Keyword),
        Just(CompletionEntryKind::Snippet),
        Just(CompletionEntryKind::EnumMember),
        Just(CompletionEntryKind::Other),
    ]
}

/// Returns a strategy for any target.
fn target_strategy() -> impl Strategy<Value = InheritanceTarget> {
    (relationship(), "\\PC{0,32}", entry_kind(), prop::option::of("\\PC{0,32}"), prop::option::of(0..=u32::MAX), prop::option::of(0..=u32::MAX))
        .prop_map(|(relationship, name, kind, path, line, column)| InheritanceTarget { relationship, name, kind, path, line, column })
}

/// Returns a strategy for any item.
fn item_strategy() -> impl Strategy<Value = InheritanceMarginItem> {
    (0..=u32::MAX, "\\PC{0,32}", entry_kind(), prop::option::of("\\PC{0,32}"), collection::vec(target_strategy(), 0..4))
        .prop_map(|(line, name, kind, title, targets)| InheritanceMarginItem { line, name, kind, title, targets })
}

/// Returns a strategy for any outcome.
fn outcome() -> impl Strategy<Value = InheritanceMarginOutcome> {
    prop_oneof![
        collection::vec(item_strategy(), 0..4).prop_map(|items| InheritanceMarginOutcome::Completed { items }),
        Just(InheritanceMarginOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| InheritanceMarginOutcome::Failed { message }),
    ]
}

proptest! {
    /// Covers INHERIT-031.
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = InheritanceMarginResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: InheritanceMarginResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
