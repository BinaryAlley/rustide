//! The [`TextQuery`] type.

use std::fmt;

use crate::SearchOption;

/// The most characters of the text that a message or a title repeats.
const MAXIMUM_QUOTED_LENGTH: usize = 100;

/// What a search looks for: a text and how it has to match (FINDFILES-003). The text can be one that is kept from AI agents, so the form for debugging, which
/// can get into a log, leaves it out (DEBUGRUN-082).
#[derive(Clone, PartialEq, Eq)]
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

impl fmt::Debug for TextQuery {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = formatter.debug_struct("TextQuery");
        shown.field("should_match_case", &self.should_match_case).field("should_match_whole_word", &self.should_match_whole_word);
        shown.field("should_use_expressions", &self.should_use_expressions).finish_non_exhaustive()
    }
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
