//! Unit tests for [`SourceFile`].

use crate::SourceFile;

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let source = SourceFile { name: "Program.cs".to_owned(), path: "C:\\shop\\Program.cs".to_owned() };

    // Act
    let json = serde_json::to_string(&source).expect("a source file always serializes");

    // Assert
    assert_eq!(json, r#"{"name":"Program.cs","path":"C:\\shop\\Program.cs"}"#);
}

#[test]
fn deserialize_when_json_is_the_wire_format_should_return_the_source_file() {
    // Act
    let source = serde_json::from_str::<SourceFile>(r#"{"name":"Cart.cs","path":"/shop/Cart.cs"}"#);

    // Assert
    assert_eq!(source.ok(), Some(SourceFile { name: "Cart.cs".to_owned(), path: "/shop/Cart.cs".to_owned() }));
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<SourceFile>(r#"{"name":"a","path":"b","sourceReference":3}"#);

    // Assert
    let error = result.expect_err("a source file with an unknown field must be rejected");
    assert!(error.to_string().contains("sourceReference"), "unexpected error: {error}");
}
