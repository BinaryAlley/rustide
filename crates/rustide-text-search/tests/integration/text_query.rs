//! Integration tests for [`TextQuery`].

use rustide_text_search::{SearchOption, TextPattern, TextQuery};

/// Covers FINDFILES-003.
#[test]
fn is_on_when_one_option_is_on_should_be_so_for_that_one_only() {
    for on in SearchOption::ALL {
        // Arrange
        let query = TextQuery {
            text: "Cart".to_owned(),
            should_match_case: on == SearchOption::MatchCase,
            should_match_whole_word: on == SearchOption::MatchWholeWord,
            should_use_expressions: on == SearchOption::UseRegularExpressions,
        };

        // Act
        let options_that_are_on: Vec<SearchOption> = SearchOption::ALL.into_iter().filter(|option| query.is_on(*option)).collect();

        // Assert
        assert_eq!(options_that_are_on, [on]);
    }
}

/// A message and a title are one line, however the text looks, and no longer than they can show.
#[test]
fn quoted_when_the_text_has_several_lines_or_is_long_should_return_one_short_line() {
    let long = "ü".repeat(1_000);
    for (text, expected) in [("cart", "cart"), ("cart\r\ntwo\t", "cart  two "), ("", "")] {
        // Arrange
        let query = TextQuery { text: text.to_owned(), should_match_case: false, should_match_whole_word: false, should_use_expressions: false };

        // Act
        let (quoted, cut) = (query.quoted(), TextQuery { text: long.clone(), ..query }.quoted());

        // Assert
        assert_eq!(quoted, expected);
        assert!(!cut.is_empty() && cut.len() < long.len() && long.starts_with(&cut), "{cut}");
    }
}

/// Covers DEBUGRUN-082: a search text can be one that is kept from agents, so the form for debugging, which gets into logs, has only the options.
#[test]
fn fmt_when_there_is_a_text_should_not_show_it() {
    // Arrange
    let query = TextQuery { text: "token7413".to_owned(), should_match_case: true, should_match_whole_word: false, should_use_expressions: false };

    // Act
    let shown = [format!("{query:?}"), format!("{:?}", TextPattern::new(&query))];

    // Assert
    for text in shown {
        assert!(text.contains("should_match_case: true") && !text.contains("token7413"), "{text}");
    }
}
