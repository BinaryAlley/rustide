//! The [`TextQuery`] type.

use crate::SearchOption;

/// The most characters of the text that a message or a title repeats.
const MAXIMUM_QUOTED_LENGTH: usize = 100;

/// What a search looks for: a text and how it has to match (FINDFILES-003).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextQuery {
    /// The text, or the regular expression.
    pub text: String,
    /// Whether capitals and small letters differ.
    pub should_match_case: bool,
    /// Whether a match has to begin and end where a word does.
    pub should_match_whole_word: bool,
    /// Whether the text is a regular expression.
    pub should_use_expressions: bool,
}

impl TextQuery {
    /// Returns whether `option` is on.
    pub const fn is_on(&self, option: SearchOption) -> bool {
        match option {
            SearchOption::MatchCase => self.should_match_case,
            SearchOption::MatchWholeWord => self.should_match_whole_word,
            SearchOption::UseRegularExpressions => self.should_use_expressions,
        }
    }

    /// Returns the text as a message or a title repeats it: in one line, and cut when it is long.
    pub fn quoted(&self) -> String {
        quoted(&self.text)
    }
}

/// Returns `text`, which somebody typed into a search, as a message or a title repeats it: in one line, and cut when it is long.
pub fn quoted(text: &str) -> String {
    text.chars().take(MAXIMUM_QUOTED_LENGTH).map(|character| if character.is_control() { ' ' } else { character }).collect()
}
