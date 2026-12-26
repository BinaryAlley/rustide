//! Unit tests for [`ProjectKindOption`].

use proptest::{collection, option, prelude::*};

use crate::{ProjectKindOption, ProjectKindOptionChoice, ProjectKindOptionType, ProjectKindOptionUse};

/// The JSON of a choice that depends on two other options.
const EXAMPLE: &str = concat!(
    r#"{"name":"System","displayName":"Container system","description":"Where it runs","type":{"kind":"choice","choices":["#,
    r#"{"value":"linux","displayName":"Linux","description":"A small one"},{"value":"windows","displayName":"Windows","description":null}]},"#,
    r#""defaultValue":"linux","isRequired":true,"usableWith":{"optionNames":["Container","Framework"],"valueCombinations":[["true","net11.0"]]}}"#,
);

/// Returns the option [`EXAMPLE`] is the JSON of.
fn example() -> ProjectKindOption {
    ProjectKindOption {
        name: "System".to_owned(),
        display_name: "Container system".to_owned(),
        description: Some("Where it runs".to_owned()),
        option_type: ProjectKindOptionType::Choice {
            choices: vec![
                ProjectKindOptionChoice { value: "linux".to_owned(), display_name: "Linux".to_owned(), description: Some("A small one".to_owned()) },
                ProjectKindOptionChoice { value: "windows".to_owned(), display_name: "Windows".to_owned(), description: None },
            ],
        },
        default_value: Some("linux".to_owned()),
        is_required: true,
        usable_with: Some(ProjectKindOptionUse {
            option_names: vec!["Container".to_owned(), "Framework".to_owned()],
            value_combinations: vec![vec!["true".to_owned(), "net11.0".to_owned()]],
        }),
    }
}

/// Covers NEWPROJ-082: the fields in the order of the table.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Act
    let json = serde_json::to_string(&example()).expect("an option always serializes");

    // Assert
    assert_eq!(json, EXAMPLE);
    assert_eq!(serde_json::from_str::<ProjectKindOption>(&json).expect("serialized output always deserializes"), example());
}

/// Covers NEWPROJ-037 and NEWPROJ-082: the types without other fields, for an option that always has an effect.
#[test]
fn serialize_when_the_option_is_no_choice_should_produce_the_wire_format_of_its_type() {
    // Arrange
    let cases = [(ProjectKindOptionType::YesNo, "yesNo"), (ProjectKindOptionType::Text, "text"), (ProjectKindOptionType::Number, "number")];

    for (option_type, expected) in cases {
        let option = ProjectKindOption { option_type, description: None, default_value: None, is_required: false, usable_with: None, ..example() };

        // Act
        let json = serde_json::to_string(&option).expect("an option always serializes");

        // Assert
        assert_eq!(
            json,
            format!(
                concat!(
                    r#"{{"name":"System","displayName":"Container system","description":null,"type":{{"kind":"{}"}},"defaultValue":null,"#,
                    r#""isRequired":false,"usableWith":null}}"#,
                ),
                expected
            )
        );
        assert_eq!(serde_json::from_str::<ProjectKindOption>(&json).expect("serialized output always deserializes"), option);
    }
}

/// Covers NEWPROJ-082: what the table does not list is rejected.
#[test]
fn deserialize_when_json_is_not_of_the_protocol_should_fail() {
    // Arrange
    let cases = [
        ("an unknown field", r#"{"name":"System""#, r#"{"extra":1,"name":"System""#),
        ("an unknown field of the type", r#"{"kind":"choice""#, r#"{"extra":1,"kind":"choice""#),
        ("an unknown field of a choice", r#"{"value":"linux""#, r#"{"extra":1,"value":"linux""#),
        ("an unknown field of the use", r#"{"optionNames""#, r#"{"extra":1,"optionNames""#),
        ("no name", r#""name":"System","#, ""),
        ("no display name", r#""displayName":"Container system","#, ""),
        ("no type", r#""type":{"#, r#""types":{"#),
        ("a type that is unknown", r#""kind":"choice""#, r#""kind":"bool""#),
        ("a choice without its values", r#""choices":["#, r#""values":["#),
        ("a value that is null", r#"{"value":"windows","displayName":"Windows","description":null}"#, "null"),
        ("a default that is no text", r#""defaultValue":"linux""#, r#""defaultValue":true"#),
        ("no word whether it is demanded", r#""isRequired":true,"#, ""),
        ("a demand that is a text", r#""isRequired":true"#, r#""isRequired":"true""#),
        ("a use without its names", r#""optionNames":["Container","Framework"],"#, ""),
        ("a combination that is no list", r#"[["true","net11.0"]]"#, r#"["true","net11.0"]"#),
        ("a combination with a value that is no text", r#"[["true","net11.0"]]"#, r#"[[true,"net11.0"]]"#),
    ];

    for (case, from, to) in cases {
        let json = EXAMPLE.replace(from, to);

        // Act
        let result = serde_json::from_str::<ProjectKindOption>(&json);

        // Assert
        assert_ne!(json, EXAMPLE, "case: {case}: the example does not hold what the case changes");
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

/// Returns a strategy for the types of an option.
fn option_type() -> impl Strategy<Value = ProjectKindOptionType> {
    let choice = ("\\PC{0,8}", "\\PC{0,8}", option::of("\\PC{0,16}")).prop_map(|(value, display_name, description)| ProjectKindOptionChoice {
        value,
        display_name,
        description,
    });
    prop_oneof![
        collection::vec(choice, 0..=3).prop_map(|choices| ProjectKindOptionType::Choice { choices }),
        Just(ProjectKindOptionType::YesNo),
        Just(ProjectKindOptionType::Text),
        Just(ProjectKindOptionType::Number),
    ]
}

/// Returns a strategy for the values of other options with which an option has an effect.
fn option_use() -> impl Strategy<Value = ProjectKindOptionUse> {
    (collection::vec("\\PC{0,8}", 0..=2), collection::vec(collection::vec("\\PC{0,8}", 0..=2), 0..=3))
        .prop_map(|(option_names, value_combinations)| ProjectKindOptionUse { option_names, value_combinations })
}

proptest! {
    /// Covers NEWPROJ-082.
    #[test]
    fn deserialize_when_given_serialized_option_should_return_the_same_option(
        name in "\\PC{0,16}",
        display_name in "\\PC{0,16}",
        description in option::of("\\PC{0,32}"),
        option_type in option_type(),
        default_value in option::of("\\PC{0,16}"),
        is_required in any::<bool>(),
        usable_with in option::of(option_use()),
    ) {
        // Arrange
        let option = ProjectKindOption { name, display_name, description, option_type, default_value, is_required, usable_with };
        let json = serde_json::to_string(&option).expect("an option always serializes");

        // Act
        let round_tripped: ProjectKindOption = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, option);
    }
}
