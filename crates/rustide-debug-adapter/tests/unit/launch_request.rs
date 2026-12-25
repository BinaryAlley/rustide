//! Unit tests for [`LaunchRequest`].

use std::collections::BTreeMap;

use proptest::{
    collection::{btree_map, vec},
    prelude::*,
};

use crate::LaunchRequest;

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let request = LaunchRequest {
        program: "C:\\shop\\Shop.App.dll".to_owned(),
        arguments: vec!["--verbose".to_owned()],
        working_directory: "C:\\shop".to_owned(),
        environment: BTreeMap::from([("SHOP_MODE".to_owned(), "test".to_owned())]),
        should_stop_at_entry: true,
        is_limited_to_user_code: true,
        should_step_over_properties: false,
    };

    // Act
    let json = serde_json::to_string(&request).expect("a launch request always serializes");

    // Assert
    assert_eq!(
        json,
        concat!(
            r#"{"program":"C:\\shop\\Shop.App.dll","args":["--verbose"],"cwd":"C:\\shop","env":{"SHOP_MODE":"test"},"#,
            r#""stopAtEntry":true,"justMyCode":true,"enableStepFiltering":false}"#
        )
    );
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<LaunchRequest>(
        r#"{"program":"a","args":[],"cwd":"","env":{},"stopAtEntry":false,"justMyCode":true,"enableStepFiltering":true,"console":"external"}"#,
    );

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("console"), "unexpected error: {error}");
}

/// Covers OPTDEBUG-022: the file with the program's own code, for each way in which a program is started.
#[test]
fn module_name_when_called_should_return_the_file_with_the_code_of_the_program() {
    // Arrange
    let cases: [(&str, &[&str], Option<&str>); 7] = [
        ("C:\\shop\\Shop.App.exe", &["other.dll"], Some("Shop.App.dll")),
        ("/shop/Shop.App", &[], Some("Shop.App.dll")),
        ("/shop/Shop.App.dll", &["--verbose"], Some("Shop.App.dll")),
        ("C:\\tools\\dotnet.exe", &["exec", "C:\\shop\\Shop.App.dll", "other.dll"], Some("Shop.App.dll")),
        ("dotnet", &["run"], None),
        ("\u{e9}", &[], Some("\u{e9}.dll")),
        ("", &[], Some(".dll")),
    ];

    for (program, arguments, expected) in cases {
        let request = LaunchRequest {
            program: program.to_owned(),
            arguments: arguments.iter().map(|argument| (*argument).to_owned()).collect(),
            working_directory: String::new(),
            environment: BTreeMap::new(),
            should_stop_at_entry: false,
            is_limited_to_user_code: true,
            should_step_over_properties: true,
        };

        // Act
        let name = request.module_name();

        // Assert
        assert_eq!(name.as_deref(), expected, "program: {program}");
    }
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        program in "\\PC{0,64}",
        arguments in vec("\\PC{0,16}", 0..=4),
        working_directory in "\\PC{0,64}",
        environment in btree_map("\\PC{0,8}", "\\PC{0,8}", 0..=4),
        flags in vec(any::<bool>(), 3..=3),
    ) {
        // Arrange
        let flag = |index: usize| flags.get(index).copied().unwrap_or_default();
        let request = LaunchRequest {
            program,
            arguments,
            working_directory,
            environment,
            should_stop_at_entry: flag(0),
            is_limited_to_user_code: flag(1),
            should_step_over_properties: flag(2),
        };
        let json = serde_json::to_string(&request).expect("a launch request always serializes");

        // Act
        let round_tripped: LaunchRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
