//! Unit tests for [`split_arguments`].

use proptest::prelude::*;

use crate::split_arguments::split_arguments;

/// Covers DEBUGRUN-181: the documented rules for spaces, quotes and backslashes.
#[test]
fn split_arguments_when_given_a_command_line_should_follow_the_rules_of_windows() {
    let cases: [(&str, &[&str]); 13] = [
        ("", &[]),
        ("  \t ", &[]),
        ("one two", &["one", "two"]),
        ("  one \t two  ", &["one", "two"]),
        (r#"--name "two words""#, &["--name", "two words"]),
        (r#"--name="two words"x"#, &["--name=two wordsx"]),
        (r#"one "" two"#, &["one", "", "two"]),
        (r#"\"one\" two"#, &["\"one\"", "two"]),
        (r"C:\river\gate \\server\share", &[r"C:\river\gate", r"\\server\share"]),
        (r#""C:\river\\" two"#, &[r"C:\river\", "two"]),
        (r#"a\\\"b c"#, &[r#"a\"b"#, "c"]),
        (r#""say ""hello"" now""#, &[r#"say "hello" now"#]),
        (r#""never closed"#, &["never closed"]),
    ];
    for (text, expected) in cases {
        // Act
        let arguments = split_arguments(text);

        // Assert
        assert_eq!(arguments, expected, "command line: {text}");
    }
}

proptest! {
    /// Covers DEBUGRUN-181: whatever the text is, words without quotes and backslashes come out as they are.
    #[test]
    fn split_arguments_when_given_plain_words_should_return_them(words in proptest::collection::vec("[^ \t\"\\\\]{1,12}", 0..=6)) {
        // Act
        let arguments = split_arguments(&words.join(" "));

        // Assert
        prop_assert_eq!(arguments, words);
    }
}
