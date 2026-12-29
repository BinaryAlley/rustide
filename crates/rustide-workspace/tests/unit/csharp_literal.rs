//! Unit tests for the functions around C# literals (specs/debugger/reading-expressions.md, EXPREAD-013).

use proptest::prelude::*;

use crate::csharp_literal::{array_length, literal_of, shown_constant};

/// Covers EXPREAD-013: numbers with their suffix, truth values, characters, texts and `null`. The texts are what the pinned debugger shows for such values, and
/// it evaluates each literal to the same value.
#[test]
fn literal_of_when_a_literal_has_exactly_the_value_should_write_it() {
    // Arrange
    let cases = [
        ("null", "Shop.App.Item", "null"),
        ("null", "int?", "null"),
        ("true", "bool", "true"),
        ("5", "int", "5"),
        ("-5", "int", "(-5)"),
        // The debugger takes the lowest one, as it is written in C#, for a `long`.
        ("-2147483648", "int", "(-2147483647-1)"),
        ("5", "uint", "5U"),
        ("-5", "long", "(-5L)"),
        // The debugger refuses the lowest one as it is written in C#.
        ("-9223372036854775808", "long", "(-9223372036854775807L-1L)"),
        ("18446744073709551615", "ulong", "18446744073709551615UL"),
        ("3.50", "decimal", "3.50M"),
        ("-3.5", "decimal", "(-3.5M)"),
        ("5", "double", "5E0D"),
        ("-0", "double", "(-0E0D)"),
        ("0.33333334", "float", "3.3333334E-1F"),
        ("120 'x'", "char", "'\\u0078'"),
        ("39 '\\''", "char", "'\\u0027'"),
        ("0 '\\0'", "char", "'\\u0000'"),
        ("\"\"", "string", "\"\""),
        ("\"null\"", "string", "\"null\""),
        ("\"a\\\"b\\\\ \\t\\r\\n\\a\\b\\f\\v é😀\"", "string", "\"a\\\"b\\\\ \\u0009\\u000d\\u000a\\u0007\\u0008\\u000c\\u000b é😀\""),
        // These come as they are, and end a line in C#.
        ("\"a\u{2028}\u{85}\u{1}\"", "string", "\"a\\u2028\\u0085\\u0001\""),
    ];

    for (text, type_name, expected) in cases {
        // Act
        let literal = literal_of(text, Some(type_name));

        // Assert
        assert_eq!(literal.as_deref(), Some(expected), "{text} of the type {type_name}");
    }
}

/// Covers EXPREAD-013 and EXPREAD-003: what is no literal, has none of exactly its type, or is told rounded, becomes none.
#[test]
fn literal_of_when_no_literal_has_exactly_the_value_should_return_none() {
    // Arrange
    let long_text = format!("\"{}\"", "a".repeat(300_000));
    let cases = [
        ("an object", "{Shop.App.Item}", Some("Shop.App.Item")),
        ("an enum", "Green", Some("Shop.App.Color")),
        ("a number without a type", "5", None),
        ("a nullable number", "5", Some("int?")),
        ("a small number, which no literal has the type of", "5", Some("byte")),
        ("a number that is too large", "2147483648", Some("int")),
        ("a negative number of a type without", "-1", Some("uint")),
        ("no number", "five", Some("int")),
        ("not a number", "-nan(ind)", Some("double")),
        ("no end", "-inf", Some("double")),
        ("not a number in other words", "NaN", Some("float")),
        ("a number that several numbers are shown as", "0.3", Some("double")),
        ("a decimal with an exponent", "1e5", Some("decimal")),
        ("a decimal with code behind it", "1M+Program.Next()", Some("decimal")),
        ("no truth value", "True", Some("bool")),
        ("half of a character", "55357 '?'", Some("char")),
        ("a character without its number", "'x'", Some("char")),
        ("a text without quotation marks", "abc", Some("string")),
        ("one quotation mark", "\"", Some("string")),
        ("a text that ends too early", "\"a\" + Program.Next() + \"b\"", Some("string")),
        ("an unknown escape", "\"\\q\"", Some("string")),
        ("an escape without its end", "\"a\\\"", Some("string")),
        ("a call without a result", "Expression has been evaluated and has no value", Some("void")),
        ("a very long text", long_text.as_str(), Some("string")),
    ];

    for (case, text, type_name) in cases {
        // Act
        let literal = literal_of(text, type_name);

        // Assert
        assert_eq!(literal, None, "{case}");
    }
}

/// Covers EXPREAD-013: the debugger tells the length of an array with the value. The texts are what the pinned one shows.
#[test]
fn array_length_when_the_debugger_shows_an_array_should_count_all_its_elements() {
    // Arrange
    let cases = [
        ("{int[4]}", Some(4)),
        ("{int[0]}", Some(0)),
        ("{int[2, 3]}", Some(6)),
        ("{int[4][]}", Some(4)),
        ("{System.Collections.Generic.List<int[]>[3]}", Some(3)),
        ("{System.Collections.Generic.Dictionary<string, int[]>[1, 2]}", Some(2)),
        ("{int[]}", None),
        ("{System.Collections.Generic.List<int[]>}", None),
        ("{int[18446744073709551615, 2]}", None),
        ("{int[-1]}", None),
        ("{int[4]", None),
        ("{>>[4]}", None),
        ("int[4]", None),
        ("\"{int[4]}\"", None),
        ("", None),
    ];

    for (text, expected) in cases {
        // Act
        let length = array_length(text);

        // Assert
        assert_eq!(length, expected, "{text}");
    }
}

/// Covers EXPREAD-002: a value that is known without the debugger is shown as the debugger shows such a value.
#[test]
fn shown_constant_when_called_should_look_like_a_value_of_the_debugger() {
    // Arrange
    let cases = [
        ("null", None, "null"),
        ("true", Some("bool"), "true"),
        ("5", Some("int"), "5"),
        ("-5L", Some("long"), "-5"),
        ("5UL", Some("ulong"), "5"),
        ("3.50M", Some("decimal"), "3.50"),
        ("2.5F", Some("float"), "2.5"),
        ("5.0", Some("double"), "5"),
        ("1E+300", Some("double"), "1e+300"),
        ("'x'", Some("char"), "120 'x'"),
        ("'\\''", Some("char"), "39 '\\''"),
        ("\"5UL\"", Some("string"), "\"5UL\""),
    ];

    for (value, type_name, expected) in cases {
        // Act
        let shown = shown_constant(value, type_name);

        // Assert
        assert_eq!(shown, expected, "{value}");
    }
}

proptest! {
    /// Whatever the debugger shows as a text, its literal is closed at its end and nowhere before, so that nothing of it can be evaluated.
    #[test]
    fn literal_of_when_the_value_is_any_text_should_be_one_closed_text(shown in "\"\\PC{0,64}\"") {
        // Act
        let literal = literal_of(&shown, Some("string"));

        // Assert
        if let Some(written) = literal {
            let inner: Vec<char> = written.chars().collect();
            prop_assert!(inner.len() >= 2 && inner.first() == Some(&'"') && inner.last() == Some(&'"'));
            let mut is_escaped = false;
            for character in inner.iter().skip(1).take(inner.len() - 2) {
                prop_assert!(is_escaped || *character != '"', "{written}");
                is_escaped = !is_escaped && *character == '\\';
            }
            prop_assert!(!is_escaped, "{written}");
        }
    }
}
