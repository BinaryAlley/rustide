//! Unit tests for [`plain_json`].

use proptest::prelude::*;
use serde_json::{Value, json};

use crate::plain_json::plain_json;

/// Covers DEBUGRUN-180: comments and commas after a last entry do not count, wherever they stand.
#[test]
fn plain_json_when_there_are_comments_and_last_commas_should_leave_the_values() {
    let cases = [
        ("a comment for a line", "{ // one\n \"a\": 1 }", json!({ "a": 1 })),
        ("a comment for a line at the end", "{ \"a\": 1 } // one", json!({ "a": 1 })),
        ("a comment inside a line", "{ \"a\": /* one * two / */ 1 }", json!({ "a": 1 })),
        ("a comment with stars", "{ \"a\": 1 /***/ }", json!({ "a": 1 })),
        ("a last comma in an object", "{ \"a\": 1, }", json!({ "a": 1 })),
        ("a last comma in a list", "[1, 2 , \n ]", json!([1, 2])),
        ("a last comma before a comment", "{ \"a\": 1, // one\n }", json!({ "a": 1 })),
        ("signs inside of a text", r#"{ "a": "http://river /* gate */ ,}" }"#, json!({ "a": "http://river /* gate */ ,}" })),
        ("a quote inside of a text", r#"{ "a": "say \"//\", } \\" }"#, json!({ "a": "say \"//\", } \\" })),
    ];
    for (name, text, expected) in cases {
        // Act
        let plain = plain_json(text);

        // Assert
        assert_eq!(serde_json::from_str::<Value>(&plain).ok(), Some(expected), "case: {name}, text: {plain}");
    }
}

/// Covers DEBUGRUN-184: what is wrong stays wrong, and stands where it stood.
#[test]
fn plain_json_when_the_text_is_broken_should_leave_the_mistake_in_its_place() {
    let cases = [
        ("a missing value behind comments", "{ /* \u{e9} */\n // two\n  \"a\": }", (3, 8)),
        ("a comment that never ends", "{} /* one", (1, 4)),
        ("two commas", "[1,,2]", (1, 4)),
        ("a comma before the first entry", "[,1]", (1, 2)),
        ("a comma alone", "{,}", (1, 2)),
    ];
    for (name, text, expected) in cases {
        // Act
        let plain = plain_json(text);

        // Assert
        let error = serde_json::from_str::<Value>(&plain).expect_err("the text is broken");
        assert_eq!((error.line(), error.column()), expected, "case: {name}, text: {plain}");
    }
}

proptest! {
    /// Covers DEBUGRUN-184: whatever the text is, it keeps its length and its lines.
    #[test]
    fn plain_json_when_given_any_text_should_keep_its_length_and_lines(text in "[ a\u{e9}\"\\\\/*,\n{}\\[\\]]{0,60}") {
        // Act
        let plain = plain_json(&text);

        // Assert
        prop_assert_eq!(plain.len(), text.len());
        prop_assert_eq!(plain.lines().count(), text.lines().count());
    }
}
