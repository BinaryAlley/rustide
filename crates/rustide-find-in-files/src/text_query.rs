//! The [`TextQuery`] type.

use crate::search_option::SearchOption;

/// What a search looks for: a text and how it has to match (FINDFILES-003).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TextQuery {
    /// The text, or the regular expression.
    pub(crate) text: String,
    /// Whether capitals and small letters differ.
    pub(crate) should_match_case: bool,
    /// Whether a match has to begin and end where a word does.
    pub(crate) should_match_whole_word: bool,
    /// Whether the text is a regular expression.
    pub(crate) should_use_expressions: bool,
}

impl TextQuery {
    /// Returns whether `option` is on.
    pub(crate) const fn is_on(&self, option: SearchOption) -> bool {
        match option {
            SearchOption::MatchCase => self.should_match_case,
            SearchOption::MatchWholeWord => self.should_match_whole_word,
            SearchOption::UseRegularExpressions => self.should_use_expressions,
        }
    }
}
