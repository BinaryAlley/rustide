//! Unit tests for [`RestoreFiles`].

use proptest::{collection, prelude::*};

use crate::RestoreFiles;

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let files = RestoreFiles {
        folder: "C:/Shop/obj".to_owned(),
        inputs: vec!["C:/Shop/Shop.csproj".to_owned(), "C:/Directory.Packages.props".to_owned()],
        central_versions_file: None,
    };

    // Act
    let json = serde_json::to_string(&files).expect("files always serialize");

    // Assert
    assert_eq!(json, r#"{"folder":"C:/Shop/obj","inputs":["C:/Shop/Shop.csproj","C:/Directory.Packages.props"]}"#);
    assert_eq!(serde_json::from_str::<RestoreFiles>(&json).expect("serialized output always deserializes"), files);
}

/// Covers NUGET-057: the file with the versions is written only when there is one.
#[test]
fn serialize_when_the_versions_are_central_should_name_their_file() {
    // Arrange
    let files = RestoreFiles {
        folder: "C:/Shop/obj".to_owned(),
        inputs: vec!["C:/Shop/Shop.csproj".to_owned()],
        central_versions_file: Some("C:/Directory.Packages.props".to_owned()),
    };

    // Act
    let json = serde_json::to_string(&files).expect("files always serialize");

    // Assert
    assert_eq!(json, r#"{"folder":"C:/Shop/obj","inputs":["C:/Shop/Shop.csproj"],"centralVersionsFile":"C:/Directory.Packages.props"}"#);
    assert_eq!(serde_json::from_str::<RestoreFiles>(&json).expect("serialized output always deserializes"), files);
}

/// Covers NUGET-057: a central file that is no absolute path is no more believed than any other file.
#[test]
fn is_plausible_when_the_central_file_is_relative_should_be_false() {
    for (central, expected) in [(absolute("Directory.Packages.props"), true), ("Directory.Packages.props".to_owned(), false), (String::new(), false)] {
        // Arrange
        let files = RestoreFiles { folder: absolute("obj"), inputs: vec![absolute("Shop.csproj")], central_versions_file: Some(central.clone()) };

        // Act
        let is_plausible = files.is_plausible();

        // Assert
        assert_eq!(is_plausible, expected, "{central}");
    }
}

/// Returns the absolute path of `name`, in the way of this operating system.
fn absolute(name: &str) -> String {
    if cfg!(windows) { format!("C:/Shop/{name}") } else { format!("/Shop/{name}") }
}

/// Covers RESTORE-046: what the host says is checked before a file is looked at.
#[test]
fn is_plausible_when_called_should_accept_only_some_absolute_files() {
    // Arrange
    let (folder, input) = (absolute("obj"), absolute("Shop.csproj"));
    let cases = [
        ("one file", folder.clone(), vec![input.clone()], true),
        ("as many as there may be", folder.clone(), vec![input.clone(); RestoreFiles::MAXIMUM_INPUT_COUNT], true),
        ("one more", folder.clone(), vec![input.clone(); RestoreFiles::MAXIMUM_INPUT_COUNT + 1], false),
        ("none", folder.clone(), Vec::new(), false),
        ("a relative file", folder.clone(), vec![input.clone(), "nuget.config".to_owned()], false),
        ("an empty path", folder, vec![input.clone(), String::new()], false),
        ("a relative folder", "obj".to_owned(), vec![input.clone()], false),
        ("no folder", String::new(), vec![input], false),
    ];
    for (case, folder_of_case, inputs, expected) in cases {
        let files = RestoreFiles { folder: folder_of_case, inputs, central_versions_file: None };

        // Act
        let is_plausible = files.is_plausible();

        // Assert
        assert_eq!(is_plausible, expected, "{case}");
    }
}

/// Covers RESTORE-046: the limit that both sides keep to.
#[test]
fn maximum_input_count_when_read_should_be_that_of_the_specification() {
    // Act
    let count = RestoreFiles::MAXIMUM_INPUT_COUNT;

    // Assert
    assert_eq!(count, 10_000);
}

/// Covers RESTORE-046: what is not a list of paths is refused, and what is refused is named.
#[test]
fn deserialize_when_the_json_is_not_that_of_the_files_should_name_the_problem() {
    // Arrange
    let cases = [
        ("a number among the files", r#"{"folder":"a","inputs":["C:/a.props",7]}"#, "integer"),
        ("a list among the files", r#"{"folder":"a","inputs":[["C:/a.props"]]}"#, "sequence"),
        ("one file without a list", r#"{"folder":"a","inputs":"C:/a.props"}"#, "string"),
        ("a folder that is a list", r#"{"folder":["a"],"inputs":[]}"#, "sequence"),
        ("no folder", r#"{"inputs":[]}"#, "folder"),
        ("two folders", r#"{"folder":"a","folder":"b","inputs":[]}"#, "duplicate"),
    ];

    for (case, json, named) in cases {
        // Act
        let result = serde_json::from_str::<RestoreFiles>(json);

        // Assert
        let error = result.expect_err(case);
        assert!(error.to_string().contains(named), "{case}: unexpected error: {error}");
    }
}

/// Covers RESTORE-046: a list with something else than paths in it is refused as a whole.
#[test]
fn deserialize_when_an_input_or_a_list_is_null_should_fail() {
    for json in [r#"{"folder":"a","inputs":[null]}"#, r#"{"folder":"a","inputs":null}"#, r#"{"folder":null,"inputs":[]}"#, r#"{"folder":"a"}"#] {
        // Act
        let result = serde_json::from_str::<RestoreFiles>(json);

        // Assert
        assert!(result.is_err(), "{json}");
    }
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<RestoreFiles>(r#"{"folder":"a","inputs":[],"extra":1}"#);

    // Assert
    let error = result.expect_err("files with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_files_should_return_the_same_files(folder in "\\PC{0,32}", inputs in collection::vec("\\PC{0,32}", 0..=4)) {
        // Arrange
        let files = RestoreFiles { folder, inputs, central_versions_file: None };
        let json = serde_json::to_string(&files).expect("files always serialize");

        // Act
        let round_tripped: RestoreFiles = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, files);
    }
}
