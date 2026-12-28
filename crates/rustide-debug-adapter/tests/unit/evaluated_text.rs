//! Unit tests for [`check_evaluated_text`].

use proptest::prelude::*;

use crate::{EvaluatedTextError, check_evaluated_text};

#[test]
fn check_evaluated_text_when_the_debugger_can_take_the_text_should_accept_it() {
    // Arrange
    let brackets = format!("{}total{}", "(".repeat(100), ")".repeat(100));
    let chain = format!("1{}", " + 1".repeat(249));
    let brackets_beside_each_other = "()[]{}".repeat(80);
    let brackets_in_a_text = format!("\"{}\"", "(".repeat(5_000));
    let brackets_in_a_comment = format!("total /*{}*/", "(".repeat(5_000));
    let longest = "a".repeat(65_536);
    let cases = [
        ("nothing", ""),
        ("an ordinary expression", "basket.Items[total - 9].Name == @\"pear\" && letter != '\\''"),
        ("letters of other languages", "größe + 数量 + \"é\""),
        ("an emoji in a text", "\"😀\""),
        ("an emoji in a verbatim text", "@\"a\"\"😀\n😀\""),
        ("an emoji in a character literal", "'😀'"),
        ("an emoji behind an escaped quote", "\"\\\"😀\""),
        ("an emoji in a text that is not closed", "\"😀"),
        ("an emoji in a line comment", "total // 😀"),
        ("an emoji in a block comment", "total /* \n 😀 */ + 1"),
        ("an emoji in a documentation comment", "/// <😀>\ntotal"),
        ("an escape for an emoji", "\"\\U0001F600\""),
        ("two escapes for an emoji", "\"\\ud83d\\ude00\""),
        ("two short escapes for an emoji", "\"\\xd83d\\xde00\""),
        ("an escape in a verbatim text", "@\"\\ud83d\""),
        ("a dollar sign in a text", "\"$\\\"\" + \"#\""),
        ("a line break outside of texts", "total\r\n+ 1"),
        ("a line break in a verbatim text", "@\"a\nb\""),
        ("a text that is not closed", "\"open"),
        ("a backslash at the end", "\"open\\"),
        ("a hundred brackets", &brackets),
        ("many brackets beside each other", &brackets_beside_each_other),
        ("as many parts as allowed", &chain),
        ("many brackets in a text", &brackets_in_a_text),
        ("many brackets in a comment", &brackets_in_a_comment),
        ("as many characters as allowed", &longest),
    ];

    for (case, text) in cases {
        // Act
        let result = check_evaluated_text(text);

        // Assert
        assert_eq!(result, Ok(()), "case: {case}");
    }
}

#[test]
fn check_evaluated_text_when_the_text_can_end_the_debugger_should_say_why() {
    // Arrange
    let cases = [
        ("an emoji", "total + 😀", EvaluatedTextError::WideCharacter),
        ("a letter beyond the basic plane", "𝒳", EvaluatedTextError::WideCharacter),
        ("an emoji behind a text", "\"a\"😀", EvaluatedTextError::WideCharacter),
        ("an emoji behind a verbatim text", "@\"\\\"😀\"", EvaluatedTextError::WideCharacter),
        ("an emoji in the middle of a raw text", "\"\"\"a\"😀\"b\"\"\"", EvaluatedTextError::WideCharacter),
        ("an emoji behind a block comment", "/* /* */ 😀 */", EvaluatedTextError::WideCharacter),
        ("half of an emoji", "\"\\ud83d\"", EvaluatedTextError::HalfCharacter),
        ("the other half", "\"a\\ude00\"", EvaluatedTextError::HalfCharacter),
        ("the halves in the wrong order", "\"\\ude00\\ud83d\"", EvaluatedTextError::HalfCharacter),
        ("the halves apart", "\"\\ud83d \\ude00\"", EvaluatedTextError::HalfCharacter),
        ("half by a short escape", "\"\\xD83D\"", EvaluatedTextError::HalfCharacter),
        ("half by a long escape", "\"\\U0000d83d\"", EvaluatedTextError::HalfCharacter),
        ("half in a character literal", "'\\ud83d'", EvaluatedTextError::HalfCharacter),
        ("NUL", "total\0+ 1", EvaluatedTextError::NulCharacter),
        ("NUL in a text", "\"a\0b\"", EvaluatedTextError::NulCharacter),
        ("a text with a dollar sign", "$\"{total}\"", EvaluatedTextError::InterpolatedText),
        ("a verbatim one", "$@\"{total}\"", EvaluatedTextError::InterpolatedText),
        ("a verbatim one the other way round", "@$\"{total}\"", EvaluatedTextError::InterpolatedText),
        ("a directive", "#region \"\ntotal", EvaluatedTextError::Directive),
    ];

    for (case, text, expected) in cases {
        // Act
        let result = check_evaluated_text(text);

        // Assert
        assert_eq!(result, Err(expected), "case: {case}");
    }
}

#[test]
fn check_evaluated_text_when_a_line_ends_in_a_text_should_refuse_it_at_each_kind_of_line_break() {
    for line_break in ["\n", "\r", "\u{85}", "\u{2028}", "\u{2029}", "\\\n"] {
        // Act
        let in_text = check_evaluated_text(&format!("\"a{line_break}\"😀\""));
        let behind_comment = check_evaluated_text(&format!("total // a{}😀", line_break.trim_start_matches('\\')));

        // Assert
        assert_eq!(in_text, Err(EvaluatedTextError::LineBreakInLiteral), "line break: {line_break:?}");
        assert_eq!(behind_comment, Err(EvaluatedTextError::WideCharacter), "line break: {line_break:?}");
    }
}

#[test]
fn check_evaluated_text_when_the_text_is_nested_too_deeply_or_too_long_should_refuse_it() {
    // Arrange
    let cases = [
        ("round brackets", "(".repeat(101), EvaluatedTextError::NestedTooDeeply),
        ("square brackets", "a[".repeat(101), EvaluatedTextError::NestedTooDeeply),
        ("curly brackets", "{".repeat(101), EvaluatedTextError::NestedTooDeeply),
        ("brackets that are closed wrongly", "{)".repeat(251), EvaluatedTextError::TooManyParts),
        ("type arguments", "a<".repeat(251), EvaluatedTextError::TooManyParts),
        ("signs", "- ".repeat(501), EvaluatedTextError::TooManyParts),
        ("signs without spaces", "!".repeat(501), EvaluatedTextError::TooManyParts),
        ("words", "await ".repeat(501), EvaluatedTextError::TooManyParts),
        ("texts", "\"\"".repeat(501), EvaluatedTextError::TooManyParts),
        ("a chain", format!("1{}", "+1".repeat(250)), EvaluatedTextError::TooManyParts),
        ("elements in a documentation comment", format!("/// {}", "<a>".repeat(251)), EvaluatedTextError::TooManyParts),
        ("elements in a documentation block", format!("/** {}*/", "<a>".repeat(251)), EvaluatedTextError::TooManyParts),
        ("a name", "ä".repeat(65_537), EvaluatedTextError::TooLong),
    ];

    for (case, text, expected) in cases {
        // Act
        let result = check_evaluated_text(&text);

        // Assert
        assert_eq!(result, Err(expected), "case: {case}");
    }
}

proptest! {
    #[test]
    fn check_evaluated_text_when_an_emoji_stands_in_front_of_any_text_should_refuse_it(text in "\\PC{0,64}") {
        // Act
        let result = check_evaluated_text(&format!("😀{text}"));

        // Assert
        prop_assert_eq!(result, Err(EvaluatedTextError::WideCharacter));
    }
}
