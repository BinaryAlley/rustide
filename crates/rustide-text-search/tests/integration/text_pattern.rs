//! Integration tests for [`TextPattern`]: what a query finds, and what is said about one that cannot be searched for. What Find in Files makes of it is tested
//! there.

use rustide_text_search::{SearchOption, TextPattern, TextQuery};

/// Returns the query for `text` with the options `on`.
fn query(text: &str, on: &[SearchOption]) -> TextQuery {
    TextQuery {
        text: text.to_owned(),
        should_match_case: on.contains(&SearchOption::MatchCase),
        should_match_whole_word: on.contains(&SearchOption::MatchWholeWord),
        should_use_expressions: on.contains(&SearchOption::UseRegularExpressions),
    }
}

/// Covers FINDFILES-003 and FINDFILES-015: each option decides about what it names, and signs of expressions are plain text without that option.
#[test]
fn compile_when_options_are_chosen_should_find_what_they_allow() {
    use SearchOption::{MatchCase, MatchWholeWord, UseRegularExpressions};
    let cases: [(&str, &[SearchOption], &str, &[&str]); 8] = [
        ("cart", &[], "Cart carts", &["Cart", "cart"]),
        ("cart", &[MatchCase], "Cart carts", &["cart"]),
        ("cart", &[MatchWholeWord], "Cart carts", &["Cart"]),
        ("a.c", &[], "abc a.c", &["a.c"]),
        ("a.c", &[UseRegularExpressions], "abc a.c", &["abc", "a.c"]),
        ("a|ab", &[UseRegularExpressions, MatchWholeWord], "ab a", &["ab", "a"]),
        ("^x$", &[UseRegularExpressions], "x\r\nx\rx\ny x", &["x", "x", "x"]),
        ("a.*", &[UseRegularExpressions], "ab\r\nac", &["ab", "ac"]),
    ];
    for (text, options, searched, expected) in cases {
        // Act
        let pattern = TextPattern::new(&query(text, options)).and_then(|checked| checked.compile()).expect("the query is valid");

        // Assert
        let found: Vec<&str> = pattern.find_iter(searched).map(|found| found.as_str()).collect();
        assert_eq!(found, expected, "{text} with {options:?}");
    }
}

/// Covers FINDFILES-004 and FINDFILES-017: whatever is wrong is said in one line.
#[test]
fn new_when_the_query_cannot_be_searched_for_should_say_why() {
    let cases = [
        ("", false, "no text"),
        ("", true, "no text"),
        ("a)|(b", true, "not valid"),
        ("(a", true, "not valid"),
        ("a\n(", true, "not valid"),
        (r"\p{NoSuchClass}", true, "not valid"),
        (r"(a)\1", true, "not supported"),
        ("(?=a)b", true, "not supported"),
        ("(?>a)b", true, "not supported"),
        (r"\p{IsGreek}", true, "not supported"),
        (r"(\w{1000}){1000}", true, "too large"),
        (r"(?:[ab]{1000}|\b){1000}", true, "too large"),
    ];
    for (text, is_expression, expected) in cases {
        // Arrange
        let options: &[SearchOption] = if is_expression { &[SearchOption::UseRegularExpressions] } else { &[] };

        // Act
        let checked = TextPattern::new(&query(text, options));

        // Assert
        assert!(checked.as_ref().is_err_and(|message| message.contains(expected) && message.lines().count() == 1), "{text:?}: {checked:?}");
    }
}
