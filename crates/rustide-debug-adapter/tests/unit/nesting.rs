//! Unit tests for how deep the lists and objects of a message lie in each other.

use super::*;

/// Covers DEBUGRUN-026: 128 levels are taken and one more is not, whether they are lists or objects, wherever they stand, and also when they never end.
/// Brackets in a text do not count, nor do lists beside each other.
#[test]
fn is_nested_too_deeply_when_levels_are_counted_should_take_128_of_them() {
    // Arrange
    let lists = |count: usize| format!("{}{}", "[".repeat(count), "]".repeat(count));
    let objects = |count: usize| format!("{}1{}", r#"{"a":"#.repeat(count), "}".repeat(count));
    let cases = [
        ("nothing", String::new(), false),
        ("as many lists as are taken", lists(128), false),
        ("one list more", lists(129), true),
        ("as many objects as are taken", objects(128), false),
        ("one object more", objects(129), true),
        ("lists that never end", "[".repeat(1_000_000), true),
        ("the deep part at the end", format!(r#"{{"a":[1,2],"b":{}}}"#, lists(128)), true),
        ("lists beside each other", format!("[{}[]]", "[],".repeat(10_000)), false),
        ("brackets in a text", format!(r#"{{"a":"{}"}}"#, r#"[{\"\\"#.repeat(1_000)), false),
        ("brackets behind a text that ends with a backslash", format!(r#"["\\",{}]"#, lists(128)), true),
        ("more ends than beginnings", format!("{}{}", "]".repeat(5), lists(128)), false),
    ];

    for (case, message, expected) in cases {
        // Act
        let is_too_deep = is_nested_too_deeply(message.as_bytes());

        // Assert
        assert_eq!(is_too_deep, expected, "case: {case}");
    }
}
