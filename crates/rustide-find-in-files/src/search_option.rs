//! The [`SearchOption`] type.

/// An option of a search that is on or off (FINDFILES-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchOption {
    /// Capitals and small letters differ.
    MatchCase,
    /// Only whole words match.
    MatchWholeWord,
    /// The text is a regular expression.
    UseRegularExpressions,
}

impl SearchOption {
    /// Every option, in the order in which the window shows them.
    pub(crate) const ALL: [Self; 3] = [Self::MatchCase, Self::MatchWholeWord, Self::UseRegularExpressions];

    /// Returns what commands and states call the option.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::MatchCase => "matchCase",
            Self::MatchWholeWord => "matchWholeWord",
            Self::UseRegularExpressions => "useRegularExpressions",
        }
    }

    /// Returns what the windows call the option.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::MatchCase => "Match case",
            Self::MatchWholeWord => "Match whole word",
            Self::UseRegularExpressions => "Use regular expressions",
        }
    }
}
