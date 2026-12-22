//! Unit tests for reading the JSON that the client of a container engine prints (CONTAINERS-112).

use serde_json::json;

use crate::{
    engine_json::{DEPTH_LIMIT, indented, parse_objects, parse_value, text_of},
    error::EngineError,
};

/// Returns JSON text of `depth` lists, one inside the other.
fn nested(depth: usize) -> String {
    format!("{}{}", "[".repeat(depth), "]".repeat(depth))
}

/// Covers CONTAINERS-112: the boundary of the depth.
#[test]
fn parse_value_when_the_text_is_nested_deeper_than_the_limit_should_not_read_it() {
    // Arrange
    let cases = [(DEPTH_LIMIT - 1, true), (DEPTH_LIMIT, true), (DEPTH_LIMIT + 1, false), (100_000, false)];

    for (depth, is_read) in cases {
        // Act
        let value = parse_value(&nested(depth));

        // Assert
        assert_eq!(value.is_some(), is_read, "depth: {depth}");
    }
}

/// Covers CONTAINERS-112: brackets inside a text do not count as depth.
#[test]
fn parse_value_when_a_text_holds_many_brackets_should_read_it() {
    // Arrange
    let text = format!("{{\"Name\":\"{}\\\"{}\"}}", "[{".repeat(200), "[".repeat(200));

    // Act
    let value = parse_value(&text);

    // Assert
    assert!(value.is_some_and(|read| read["Name"].as_str().is_some_and(|name| name.len() == 601)));
}

/// Covers CONTAINERS-112.
#[test]
fn parse_value_when_the_text_is_not_json_should_return_nothing() {
    for text in ["", "   ", "{", "{\"ID\":}", "web-shop", "{\"ID\":\"a\"} trailing", "\u{feff}{}"] {
        // Act
        let value = parse_value(text);

        // Assert
        assert_eq!(value, None, "text: {text:?}");
    }
}

/// Covers CONTAINERS-112.
#[test]
fn parse_objects_when_the_output_has_a_line_for_each_object_should_return_them_in_order_and_leave_out_what_is_no_object() {
    // Arrange
    let output = b"{\"ID\":\"a\"}\r\n\r\nnot json\n[1,2]\n\"text\"\n  {\"ID\":\"b\"}  \n{\"ID\":\n";

    // Act
    let objects = parse_objects(output);

    // Assert
    let ids: Vec<_> = objects.expect("two lines can be used").iter().map(|object| object["ID"].clone()).collect();
    assert_eq!(ids, [json!("a"), json!("b")]);
}

/// Covers CONTAINERS-112: a client that prints one list for all is read as well.
#[test]
fn parse_objects_when_the_output_is_one_list_should_return_its_objects() {
    // Arrange
    let output = b"[\n  {\"Id\": \"a\"},\n  7,\n  {\"Id\": \"b\"}\n]\n";

    // Act
    let objects = parse_objects(output);

    // Assert
    assert_eq!(objects.map(|read| read.len()), Ok(2));
}

/// Covers CONTAINERS-112.
#[test]
fn parse_objects_when_the_output_is_empty_should_return_no_objects() {
    for output in [&b""[..], b"\n\r\n  \n", b"[]", b" [ ] \n"] {
        // Act
        let objects = parse_objects(output);

        // Assert
        assert_eq!(objects, Ok(Vec::new()), "output: {output:?}");
    }
}

/// Covers CONTAINERS-112 and CONTAINERS-016.
#[test]
fn parse_objects_when_no_line_can_be_used_should_say_that_the_output_was_not_understood() {
    for output in [&b"CONTAINER ID   IMAGE   NAMES\n0123456789ab   sample   web-shop\n"[..], b"[1, 2, 3]", b"[{\"ID\":\"a\"}", b"\xff\xfe\x00"] {
        // Act
        let objects = parse_objects(output);

        // Assert
        assert_eq!(objects, Err(EngineError::NotUnderstood), "output: {output:?}");
    }
}

/// Covers CONTAINERS-112: bytes that are no UTF-8 are replaced, and the line is still read.
#[test]
fn parse_objects_when_a_text_holds_wrong_bytes_should_read_the_line_with_each_replaced() {
    // Arrange
    let output = b"{\"ID\":\"a\",\"Names\":\"web\xff\xfeshop\"}\n";

    // Act
    let objects = parse_objects(output);

    // Assert
    let names: Vec<_> = objects.expect("the line can be used").iter().map(|object| object["Names"].clone()).collect();
    assert_eq!(names, [json!("web\u{fffd}\u{fffd}shop")]);
}

/// Covers CONTAINERS-112: a field of the wrong type counts as absent.
#[test]
fn text_of_when_called_should_return_the_first_of_the_names_that_holds_a_text() {
    // Arrange
    let value = json!({ "ID": 7, "Id": "abc", "Names": ["web"], "State": null });
    let object = value.as_object().expect("an object");

    // Act
    let texts =
        [text_of(object, &["ID", "Id"]), text_of(object, &["Id", "ID"]), text_of(object, &["Names"]), text_of(object, &["State"]), text_of(object, &[])];

    // Assert
    assert_eq!(texts, [Some("abc"), Some("abc"), None, None, None]);
}

/// Covers CONTAINERS-044: two spaces of indentation, in the order and with the values that the client printed.
#[test]
fn indented_when_called_should_indent_the_text_by_two_spaces_and_keep_its_order_and_values() {
    // Arrange
    let text = "[\n    {\n        \"Name\": \"/web-shop\",\n        \"Id\": \"abc\",\n        \"Args\": [],\n        \"Size\": 1.50,\n        \"Config\": {\"Env\": [\"A={[,]}\\\"\", \"B\"], \"Tty\": false, \"Empty\": {}}\n    }\n]\n";

    // Act
    let lines = indented(text);

    // Assert
    assert_eq!(
        lines,
        [
            "[",
            "  {",
            "    \"Name\": \"/web-shop\",",
            "    \"Id\": \"abc\",",
            "    \"Args\": [],",
            "    \"Size\": 1.50,",
            "    \"Config\": {",
            "      \"Env\": [",
            "        \"A={[,]}\\\"\",",
            "        \"B\"",
            "      ],",
            "      \"Tty\": false,",
            "      \"Empty\": {}",
            "    }",
            "  }",
            "]",
        ]
    );
}

#[test]
fn indented_when_the_text_is_one_value_should_return_one_line() {
    for (text, expected) in [("  \"web\"  ", "\"web\""), ("17", "17"), ("{}", "{}"), ("[ ]", "[]")] {
        // Act
        let lines = indented(text);

        // Assert
        assert_eq!(lines, [expected], "text: {text:?}");
    }
}
