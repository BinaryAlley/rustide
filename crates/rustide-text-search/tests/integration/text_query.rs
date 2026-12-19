//! Integration tests for [`TextQuery`].

use rustide_text_search::{SearchOption, TextQuery};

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
