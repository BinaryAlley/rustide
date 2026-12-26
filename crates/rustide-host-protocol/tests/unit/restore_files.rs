//! Unit tests for [`RestoreFiles`].

use crate::RestoreFiles;

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let files = RestoreFiles { folder: "C:/Shop/obj".to_owned(), inputs: vec!["C:/Shop/Shop.csproj".to_owned(), "C:/Directory.Packages.props".to_owned()] };

    // Act
    let json = serde_json::to_string(&files).expect("files always serialize");

    // Assert
    assert_eq!(json, r#"{"folder":"C:/Shop/obj","inputs":["C:/Shop/Shop.csproj","C:/Directory.Packages.props"]}"#);
    assert_eq!(serde_json::from_str::<RestoreFiles>(&json).expect("serialized output always deserializes"), files);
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
        let files = RestoreFiles { folder: folder_of_case, inputs };

        // Act
        let is_plausible = files.is_plausible();

        // Assert
        assert_eq!(is_plausible, expected, "{case}");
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
