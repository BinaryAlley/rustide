//! The [`FindChoice`] type.

use crate::{search_option::SearchOption, text_query::TextQuery};

/// What the user chooses in the window "Find and Replace", from top to bottom (FINDFILES-003). [`Self::is_implemented`] is the one place that knows which of
/// them do something yet: the window marks the others and the command that changes a choice refuses them by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FindChoice {
    /// The text to search for.
    Text,
    /// An option that is on or off.
    Option(SearchOption),
    /// Where to look.
    LookIn,
    /// Whether files are searched that projects refer to outside of them (FINDFILES-014).
    IncludeExternalItems,
    /// Whether open documents are searched that belong to no project (FINDFILES-014).
    IncludeMiscellaneousFiles,
    /// The patterns that say which files are searched (FINDFILES-013).
    FileTypes,
    /// Whether the results are added to those before (FINDFILES-037).
    AppendResults,
}

impl FindChoice {
    /// Every choice, in the order in which the window shows them.
    pub(crate) const ALL: [Self; 9] = [
        Self::Text,
        Self::Option(SearchOption::MatchCase),
        Self::Option(SearchOption::MatchWholeWord),
        Self::Option(SearchOption::UseRegularExpressions),
        Self::LookIn,
        Self::IncludeExternalItems,
        Self::IncludeMiscellaneousFiles,
        Self::FileTypes,
        Self::AppendResults,
    ];

    /// Returns the choice that commands call `name`, or `None` when there is none.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.name() == name)
    }

    /// Returns what commands and states call the choice.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Option(option) => option.name(),
            Self::LookIn => "lookIn",
            Self::IncludeExternalItems => "includeExternalItems",
            Self::IncludeMiscellaneousFiles => "includeMiscellaneousFiles",
            Self::FileTypes => "fileTypes",
            Self::AppendResults => "appendResults",
        }
    }

    /// Returns what the window calls the choice.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Text => "Find",
            Self::Option(option) => option.label(),
            Self::LookIn => "Look in",
            Self::IncludeExternalItems => "Include external items",
            Self::IncludeMiscellaneousFiles => "Include miscellaneous files",
            Self::FileTypes => "File types",
            Self::AppendResults => "Append Results",
        }
    }

    /// Returns whether the check box of the choice is on while `query` is what is looked for. One that does nothing yet shows its default
    /// (FINDFILES-003).
    pub(crate) const fn is_on(self, query: &TextQuery) -> bool {
        match self {
            Self::Option(option) => query.is_on(option),
            Self::IncludeMiscellaneousFiles => true,
            Self::Text | Self::LookIn | Self::IncludeExternalItems | Self::FileTypes | Self::AppendResults => false,
        }
    }

    /// Returns whether the choice does something yet (AGENTS.md rule 30).
    pub(crate) const fn is_implemented(self) -> bool {
        match self {
            Self::Text | Self::Option(_) | Self::LookIn => true,
            Self::IncludeExternalItems | Self::IncludeMiscellaneousFiles | Self::FileTypes | Self::AppendResults => false,
        }
    }
}
