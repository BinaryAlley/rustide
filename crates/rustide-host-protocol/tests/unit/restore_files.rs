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

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<RestoreFiles>(r#"{"folder":"a","inputs":[],"extra":1}"#);

    // Assert
    let error = result.expect_err("files with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}
