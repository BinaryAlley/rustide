//! Unit tests for reading the JSON that the client of a container engine prints (CONTAINERS-112).

use serde_json::{Value, json};

use crate::{
    engine_json::{DEPTH_LIMIT, indented, leading_text, parse_lines, parse_objects, parse_value, read_lines, text_of},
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

/// Covers CONTAINERS-112: a line of a listing is an object and what stands behind it, which is given as it is, without the spaces around it.
#[test]
fn parse_lines_when_a_line_holds_an_object_and_more_should_return_the_object_with_what_stands_behind_it() {
    // Arrange
    let cases = [
        ("nothing behind it", "{\"ID\":\"a\"}", ""),
        ("spaces behind it", "  {\"ID\":\"a\"}  \t ", ""),
        ("a text behind it", "{\"ID\":\"a\"} \"shop\"", "\"shop\""),
        ("a text right behind it", "{\"ID\":\"a\"}\"shop\"", "\"shop\""),
        ("several values behind it", "{\"ID\":\"a\"}  \"shop\" 42 [1]  ", "\"shop\" 42 [1]"),
        ("what is no JSON behind it", "{\"ID\":\"a\"} and more", "and more"),
        ("half a text behind it", "{\"ID\":\"a\"} \"shop", "\"shop"),
        ("another object behind it", "{\"ID\":\"a\"}{\"ID\":\"b\"}", "{\"ID\":\"b\"}"),
        ("a brace in a text of the object", "{\"ID\":\"a\",\"Names\":\"}{\"} \"shop\"", "\"shop\""),
    ];

    for (case, line, behind) in cases {
        // Act
        let lines = parse_lines(line.as_bytes());

        // Assert
        let read: Vec<(Value, &str)> = lines.as_ref().map_or_default(|read| read.iter().map(|(object, rest)| (object["ID"].clone(), rest.as_str())).collect());
        assert_eq!(read, [(json!("a"), behind)], "case: {case}");
    }
}

/// Covers CONTAINERS-112: the lines that do not begin with an object are left out, and the others come in their order.
#[test]
fn parse_lines_when_some_lines_do_not_begin_with_an_object_should_leave_them_out() {
    // Arrange
    let output = b"{\"ID\":\"a\"} \"shop\"\r\n\r\nnot json {\"ID\":\"x\"}\n[1,2] \"shop\"\n\"text\" {\"ID\":\"y\"}\n42\n  {\"ID\":\"b\"}  \n{\"ID\":\n";

    // Act
    let lines = parse_lines(output);

    // Assert
    let read: Vec<(Value, String)> = lines.expect("two lines can be used").into_iter().map(|(object, behind)| (object["ID"].clone(), behind)).collect();
    assert_eq!(read, [(json!("a"), "\"shop\"".to_owned()), (json!("b"), String::new())]);
}

/// Covers CONTAINERS-112: the boundary of the depth holds for the object of a line, whatever stands behind it.
#[test]
fn parse_lines_when_the_object_of_a_line_is_nested_deeper_than_the_limit_should_leave_the_line_out() {
    // Arrange
    let line = |depth: usize, behind: &str| format!("{{\"ID\":\"a\",\"Deep\":{}}}{behind}\n{{\"ID\":\"b\"}}\n", nested(depth - 1));
    let cases = [
        ("at the limit", line(DEPTH_LIMIT, ""), 2),
        ("one deeper", line(DEPTH_LIMIT + 1, ""), 1),
        ("one deeper with a text behind it", line(DEPTH_LIMIT + 1, " \"shop\""), 1),
        ("far deeper", line(100_000, ""), 1),
        ("at the limit with a deep list behind it", line(DEPTH_LIMIT, &format!(" {}", nested(100_000))), 2),
    ];

    for (case, output, count) in cases {
        // Act
        let lines = parse_lines(output.as_bytes());

        // Assert
        assert_eq!(lines.map(|read| read.len()), Ok(count), "case: {case}");
    }
}

/// Covers CONTAINERS-112: a client that prints one list for all gives its objects with nothing behind them.
#[test]
fn parse_lines_when_the_output_is_one_list_should_return_its_objects_with_nothing_behind_them() {
    // Arrange
    let output = b"[\n  {\"Id\": \"a\"},\n  7,\n  {\"Id\": \"b\"}\n]\n";

    // Act
    let lines = parse_lines(output);

    // Assert
    let read: Vec<(Value, String)> = lines.expect("the list can be used").into_iter().map(|(object, behind)| (object["Id"].clone(), behind)).collect();
    assert_eq!(read, [(json!("a"), String::new()), (json!("b"), String::new())]);
}

/// Covers CONTAINERS-112 and CONTAINERS-016.
#[test]
fn parse_lines_when_the_output_has_no_line_or_none_that_can_be_used_should_return_nothing_or_say_that_it_was_not_understood() {
    // Arrange
    let cases = [
        ("nothing", &b""[..], Ok(0)),
        ("empty lines", b"\n\r\n  \n", Ok(0)),
        ("an empty list", b" [ ] \n", Ok(0)),
        ("a table for people", b"CONTAINER ID   IMAGE\n", Err(EngineError::NotUnderstood)),
        ("texts alone", b"\"shop\"\n\"shop\"\n", Err(EngineError::NotUnderstood)),
        ("a list of numbers", b"[1, 2, 3]", Err(EngineError::NotUnderstood)),
        ("half a list", b"[{\"ID\":\"a\"}", Err(EngineError::NotUnderstood)),
        ("bytes that are no text", b"\xff\xfe\x00", Err(EngineError::NotUnderstood)),
    ];

    for (case, output, expected) in cases {
        // Act
        let lines = parse_lines(output);

        // Assert
        assert_eq!(lines.map(|read| read.len()), expected, "case: {case}");
    }
}

/// Covers CONTAINERS-112: where every line is one object, a line that holds more is no object and is left out.
#[test]
fn parse_objects_when_a_line_holds_more_than_an_object_should_leave_it_out() {
    // Arrange
    let cases = [
        ("among lines that can be used", &b"{\"ID\":\"a\"} \"shop\"\n{\"ID\":\"b\"}\n{\"ID\":\"c\"} trailing\n"[..], Ok(vec![json!("b")])),
        ("in every line", b"{\"ID\":\"a\"} \"shop\"\n{\"ID\":\"c\"}{\"ID\":\"d\"}\n", Err(EngineError::NotUnderstood)),
    ];

    for (case, output, expected) in cases {
        // Act
        let objects = parse_objects(output);

        // Assert
        assert_eq!(objects.map(|read| read.iter().map(|object| object["ID"].clone()).collect::<Vec<_>>()), expected, "case: {case}");
    }
}

/// Covers CONTAINERS-112: the value behind an object is the first JSON text of what stands there, and nothing behind that text is read.
#[test]
fn leading_text_when_the_text_begins_with_a_json_text_should_return_it_and_read_nothing_behind_it() {
    // Arrange
    let cases = [
        ("the text alone", "\"shop\"", "shop"),
        ("an empty text", "\"\"", ""),
        ("spaces before and behind it", " \t\"shop\"  ", "shop"),
        ("another text behind it", "\"shop\" \"other\"", "shop"),
        ("a word right behind it", "\"shop\"other", "shop"),
        ("half a text behind it", "\"shop\" \"oth", "shop"),
        ("an object behind it", "\"shop\"{\"ID\":\"a\"}", "shop"),
        ("written characters in it", "\"a\\\"b\\\\c\\u0041\\n\"", "a\"b\\cA\n"),
        ("a quote of another kind in it", "\"it's\"", "it's"),
    ];

    for (case, behind, expected) in cases {
        // Act
        let text = leading_text(behind);

        // Assert
        assert_eq!(text.as_deref(), Some(expected), "case: {case}");
    }
}

/// Covers CONTAINERS-112: what is no JSON text gives nothing.
#[test]
fn leading_text_when_the_text_does_not_begin_with_a_json_text_should_return_nothing() {
    // Arrange
    let deep = nested(100_000);
    let cases = [
        ("nothing", ""),
        ("spaces", "   "),
        ("a number", "42"),
        ("null", "null"),
        ("true", "true"),
        ("a list", "[\"shop\"]"),
        ("an object", "{\"project\":\"shop\"}"),
        ("a word", "shop"),
        ("a word before a text", "the \"shop\""),
        ("a text that does not end", "\"shop"),
        ("a text in single quotes", "'shop'"),
        ("a text with a character written wrongly", "\"sh\\qop\""),
        ("a list nested deeper than anything reads", deep.as_str()),
    ];

    for (case, behind) in cases {
        // Act
        let text = leading_text(behind);

        // Assert
        assert_eq!(text, None, "case: {case}");
    }
}

/// Covers CONTAINERS-114: reading stops as soon as there are as many things as are asked for, on lines and in a list, and what is left out counts for nothing.
#[test]
fn read_lines_when_the_limit_is_reached_should_look_at_nothing_behind_it() {
    // Arrange
    let cases = [
        ("lines", "{\"n\":1}\n{\"skip\":1}\n{\"n\":2}\n{\"n\":3}\n{\"n\":4}\n"),
        ("a list", "[{\"n\":1}, {\"skip\":1}, 7, {\"n\":2} , {\"n\":3},{\"n\":4}]"),
        ("a list that breaks behind the limit", "[{\"n\":1},{\"skip\":1},{\"n\":2},{\"n\":3},{\"n\""),
    ];

    for (case, output) in cases {
        let mut read_count = 0;

        // Act
        let numbers = read_lines(output.as_bytes(), 2, |object, _| {
            read_count += 1;
            object.get("n").and_then(Value::as_u64)
        });

        // Assert
        assert_eq!((numbers, read_count), (Ok(vec![1, 2]), 3), "case: {case}");
    }
}

/// Covers CONTAINERS-112: what begins like a list and is none is read line by line, and what was read of it as a list does not count.
#[test]
fn read_lines_when_a_list_is_broken_should_read_the_lines_instead() {
    // Arrange
    let deep = format!("[{{\"n\":1}},{}{}]\n{{\"n\":2}}", "[".repeat(DEPTH_LIMIT), "]".repeat(DEPTH_LIMIT));
    let cases = [
        ("a list that does not end", "[{\"n\":1}\n{\"n\":2}".to_owned()),
        ("something behind the list", "[{\"n\":1}] more\n{\"n\":2}".to_owned()),
        ("a comma without a value", "[{\"n\":1},]\n{\"n\":2}".to_owned()),
        ("a list nested deeper than the limit", deep),
    ];

    for (case, output) in cases {
        // Act
        let numbers = read_lines(output.as_bytes(), 10, |object, _| object.get("n").and_then(Value::as_u64));

        // Assert
        assert_eq!(numbers, Ok(vec![2]), "case: {case}");
    }
}
