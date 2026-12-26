//! Unit tests for [`OfferedProjectKind`].

use proptest::{collection, option, prelude::*};

use crate::{OfferedProjectKind, ProjectKindEdition, ProjectKindFramework, ProjectKindOption, ProjectKindOptionType};

/// The JSON of a kind with two editions, of which the newer one has an option.
const EXAMPLE: &str = concat!(
    r#"{"group":"River.Console","language":"C#","shortNames":["console","konsole"],"name":"Console App","description":"Talks in text é","#,
    r#""labels":["Common","Console"],"suggestedName":"ConsoleApp1","editions":[{"frameworks":[{"value":"net11.0","name":".NET 11.0"}],"#,
    r#""options":[{"name":"NativeAot","displayName":"Native","description":null,"type":{"kind":"yesNo"},"defaultValue":"false","isRequired":false,"#,
    r#""usableWith":null}]},{"frameworks":[],"options":[]}]}"#,
);

/// Returns the kind [`EXAMPLE`] is the JSON of.
fn example() -> OfferedProjectKind {
    let option = ProjectKindOption {
        name: "NativeAot".to_owned(),
        display_name: "Native".to_owned(),
        description: None,
        option_type: ProjectKindOptionType::YesNo,
        default_value: Some("false".to_owned()),
        is_required: false,
        usable_with: None,
    };
    OfferedProjectKind {
        group: "River.Console".to_owned(),
        language: Some("C#".to_owned()),
        short_names: vec!["console".to_owned(), "konsole".to_owned()],
        name: "Console App".to_owned(),
        description: Some("Talks in text é".to_owned()),
        labels: vec!["Common".to_owned(), "Console".to_owned()],
        suggested_name: Some("ConsoleApp1".to_owned()),
        editions: vec![
            ProjectKindEdition { frameworks: vec![ProjectKindFramework { value: "net11.0".to_owned(), name: ".NET 11.0".to_owned() }], options: vec![option] },
            ProjectKindEdition { frameworks: Vec::new(), options: Vec::new() },
        ],
    }
}

/// Covers NEWPROJ-058 and NEWPROJ-082: the fields in the order of the table, and the editions in the order in which they count.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Act
    let json = serde_json::to_string(&example()).expect("a kind always serializes");

    // Assert
    assert_eq!(json, EXAMPLE);
    assert_eq!(serde_json::from_str::<OfferedProjectKind>(&json).expect("serialized output always deserializes"), example());
}

/// Covers NEWPROJ-082: an unknown field is rejected in the kind and in everything it holds.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("the kind", r#"{"group""#, r#"{"extra":1,"group""#),
        ("an edition", r#"{"frameworks":[]"#, r#"{"extra":1,"frameworks":[]"#),
        ("a framework", r#"{"value""#, r#"{"extra":1,"value""#),
    ];

    for (case, from, to) in cases {
        // Act
        let result = serde_json::from_str::<OfferedProjectKind>(&EXAMPLE.replace(from, to));

        // Assert
        let error = result.expect_err("an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

/// Covers NEWPROJ-082: each field holds what the table says and nothing else, and none that must have a value is missing.
#[test]
fn deserialize_when_a_field_is_missing_or_has_the_wrong_type_should_fail() {
    // Arrange
    let cases = [
        ("no group", r#""group":"River.Console","#, ""),
        ("a group that is null", r#""group":"River.Console""#, r#""group":null"#),
        ("a language that is a number", r#""language":"C#""#, r#""language":1"#),
        ("no short names", r#""shortNames":["console","konsole"],"#, ""),
        ("one short name that is no list", r#"["console","konsole"]"#, r#""console""#),
        ("no name", r#""name":"Console App","#, ""),
        ("a label that is null", r#"["Common","Console"]"#, r#"["Common",null]"#),
        ("no editions", r#""suggestedName":"ConsoleApp1","editions":["#, r#""suggestedName":"ConsoleApp1","others":["#),
        ("an edition that is null", r#",{"frameworks":[],"options":[]}"#, ",null"),
        ("an edition without its frameworks", r#"{"frameworks":[],"#, "{"),
        ("an edition without its options", r#"{"frameworks":[],"options":[]}"#, r#"{"frameworks":[]}"#),
        ("a framework without its name", r#","name":".NET 11.0""#, ""),
        ("a framework that is a text", r#"{"value":"net11.0","name":".NET 11.0"}"#, r#""net11.0""#),
    ];

    for (case, from, to) in cases {
        let json = EXAMPLE.replace(from, to);

        // Act
        let result = serde_json::from_str::<OfferedProjectKind>(&json);

        // Assert
        assert_ne!(json, EXAMPLE, "case: {case}: the example does not hold what the case changes");
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

/// Returns a strategy for an edition without options, which have a round trip of their own.
fn edition() -> impl Strategy<Value = ProjectKindEdition> {
    collection::vec(("\\PC{0,8}", "\\PC{0,8}").prop_map(|(value, name)| ProjectKindFramework { value, name }), 0..=3)
        .prop_map(|frameworks| ProjectKindEdition { frameworks, options: Vec::new() })
}

proptest! {
    /// Covers NEWPROJ-082.
    #[test]
    fn deserialize_when_given_serialized_kind_should_return_the_same_kind(
        group in "\\PC{0,16}",
        language in option::of("\\PC{0,8}"),
        short_names in collection::vec("\\PC{0,8}", 0..=3),
        name in "\\PC{0,16}",
        description in option::of("\\PC{0,32}"),
        labels in collection::vec("\\PC{0,8}", 0..=3),
        suggested_name in option::of("\\PC{0,8}"),
        editions in collection::vec(edition(), 0..=3),
    ) {
        // Arrange
        let kind = OfferedProjectKind { group, language, short_names, name, description, labels, suggested_name, editions };
        let json = serde_json::to_string(&kind).expect("a kind always serializes");

        // Act
        let round_tripped: OfferedProjectKind = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, kind);
    }
}
