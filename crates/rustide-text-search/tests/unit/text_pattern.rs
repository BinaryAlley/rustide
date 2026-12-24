//! Unit tests for [`TextPattern`].

use regex::RegexBuilder;

use super::kind_of;
use crate::{TextPattern, TextQuery};

/// Returns the query for the regular expression `text`.
fn expression(text: &str) -> TextQuery {
    TextQuery { text: text.to_owned(), should_match_case: true, should_match_whole_word: false, should_use_expressions: true }
}

/// Covers FINDFILES-015: what the engine takes for something else than .NET does is refused, so that nobody gets wrong results without a word.
#[test]
fn new_when_the_engine_would_understand_something_else_should_say_that_it_is_not_supported() {
    for text in [
        r"\<Cart",
        r"Cart\>",
        r"\b{start}Cart",
        "[a-z-[aeiou]]",
        "[a&&b]",
        "[[:alpha:]]",
        "[a-z--b]",
        "{Cart",
        "a{,3}",
        r"[\b]",
        r"\e",
        "(?<name>a)(?<name>b)",
        r"\p{IsGreek}",
        r"[\P{IsGreek}]",
        r"\p{IsCyrillicSupplement}",
        "(?'name'a)",
        "(?#comment)a",
    ] {
        // Act
        let pattern = TextPattern::new(&expression(text));

        // Assert
        assert!(pattern.as_ref().is_err_and(|message| message.contains("not supported") && message.contains('"')), "{text}: {pattern:?}");
    }
}

#[test]
fn new_when_groups_are_nested_too_deeply_should_say_so() {
    // Act
    let pattern = TextPattern::new(&expression(&format!("{}a{}", "(".repeat(200), ")".repeat(200))));

    // Assert
    assert!(pattern.as_ref().is_err_and(|message| message.contains("too deeply")), "{pattern:?}");
}

/// Covers FINDFILES-017: the message names the place, and the rest of a long expression is not in it.
#[test]
fn new_when_the_expression_is_wrong_should_quote_the_wrong_part() {
    // Act
    let message = TextPattern::new(&expression(&format!("Cart[z-a]{}", "x".repeat(500)))).expect_err("the range is the wrong way round");

    // Assert
    assert!(message.contains("\"z-a\""), "{message}");
    assert!(message.len() < 200, "{message}");
}

#[test]
fn new_when_the_text_is_longer_than_allowed_should_refuse_it() {
    // Arrange
    let plain = |length: usize| TextQuery { text: "\u{e9}".repeat(length), should_use_expressions: false, ..expression("") };

    // Act
    let (longest, longer, expression) = (TextPattern::new(&plain(10_000)), TextPattern::new(&plain(10_001)), TextPattern::new(&expression(&"a".repeat(2_001))));

    // Assert
    assert_eq!(longest.err(), None);
    assert!(longer.is_err_and(|message| message.contains("10000")));
    assert!(expression.is_err_and(|message| message.contains("2000")));
}

/// Covers FINDFILES-003 and FINDFILES-015: a comment at the end of an expression does not take the rest of the pattern with it.
#[test]
fn compile_when_whole_words_are_wanted_and_the_expression_ends_in_a_comment_should_still_find_them() {
    // Arrange
    let query = TextQuery { should_match_whole_word: true, ..expression("(?x) Cart # the basket") };

    // Act
    let pattern = TextPattern::new(&query).and_then(|checked| checked.compile()).expect("the expression is valid");

    // Assert
    let found: Vec<usize> = pattern.find_iter("Carts Cart").map(|found| found.start()).collect();
    assert_eq!(found, [6]);
}

/// Covers FINDFILES-017: whatever passes the check can be searched with, so that a search that was started does not fail for its expression.
#[test]
fn compile_when_the_expression_is_as_large_as_allowed_should_succeed() {
    for unit in [r"\w", "[a-z]", "(?i)a", r"(?i)\pL", "(?i)\u{3b1}"] {
        // Arrange
        let repeated = |count: usize| expression(&format!("{unit}{{{count}}}"));
        let count = (1..=40).map(|power| 1_usize << power).take_while(|count| TextPattern::new(&repeated(*count)).is_ok()).last().unwrap_or(1);

        // Act
        let compiled = TextPattern::new(&repeated(count)).and_then(|checked| checked.compile());

        // Assert
        assert_eq!(compiled.err(), None, "{unit} repeated {count} times");
    }
}

/// Covers FINDFILES-004: also the longest text of characters with many forms can be searched for without regard to capitals.
#[test]
fn compile_when_the_text_is_as_long_as_allowed_should_succeed() {
    for character in ["a", "\u{3b1}", "k", "."] {
        // Arrange
        let query = TextQuery { text: character.repeat(10_000), should_match_case: false, should_match_whole_word: true, should_use_expressions: false };

        // Act
        let compiled = TextPattern::new(&query).and_then(|checked| checked.compile());

        // Assert
        assert_eq!(compiled.err(), None, "{character}");
    }
}

/// If the check lets something through that is too large after all, the search says so.
#[test]
fn compile_when_the_pattern_is_too_large_should_say_so() {
    // Arrange
    let pattern = TextPattern { expression: r"(\w{1000}){1000}".to_owned(), should_match_case: true };

    // Act
    let compiled = pattern.compile();

    // Assert
    assert!(compiled.is_err_and(|message| message.contains("too large")));
}

/// Covers DEBUGRUN-082: the engine repeats an expression that it refuses, and the log does not.
#[test]
fn kind_of_when_the_engine_refuses_an_expression_should_not_repeat_it() {
    // Arrange
    let refused = [("token7413(", 1_000_000), (r"token7413\w{100}", 10)];

    for (text, limit) in refused {
        let error = RegexBuilder::new(text).size_limit(limit).build().expect_err("the engine refuses it");

        // Act
        let kind = kind_of(&error);

        // Assert
        assert!(!kind.is_empty() && !kind.contains("token7413"), "{kind}");
    }
}
