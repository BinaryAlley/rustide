//! The [`FindChoice`] type.

use rustide_text_search::SearchOption;
use rustide_user_interface::NewText;

use crate::{find_page::FindPage, look_in::LookIn, search_choices::SearchChoices};

/// What the window and the results call the choice whether the new text takes over capitals.
pub(crate) const PRESERVE_CASE_LABEL: &str = "Preserve case";

/// What the user chooses in the window "Find and Replace", from top to bottom (FINDFILES-003). [`Self::is_implemented`] is the one place that knows which of
/// them do something yet: the window marks the others and the command that changes a choice refuses them by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FindChoice {
    /// Which page is shown (FINDFILES-002).
    Page,
    /// The text to search for.
    Text,
    /// The text that takes its place, on the page for replacing.
    NewText,
    /// An option that is on or off.
    Option(SearchOption),
    /// Whether the new text takes over capitals, on the page for replacing.
    PreserveCase,
    /// Where to look.
    LookIn,
    /// Whether files are searched that projects refer to outside of them (FINDFILES-014).
    IncludeExternalItems,
    /// Whether open documents are searched that belong to no project (FINDFILES-014).
    IncludeMiscellaneousFiles,
    /// Whether the folders below the searched ones are searched too (FINDFILES-010).
    IncludeSubfolders,
    /// Which part of the current document is searched (FINDFILES-087).
    DocumentPart,
    /// The patterns that say which files are searched (FINDFILES-013).
    FileTypes,
    /// Whether the results are added to those of a window that is there (FINDFILES-037).
    AppendResults,
    /// The window that they are added to (FINDFILES-073).
    AppendWindow,
}

impl FindChoice {
    /// Every choice, in the order in which the window shows them.
    pub(crate) const ALL: [Self; 15] = [
        Self::Page,
        Self::Text,
        Self::NewText,
        Self::Option(SearchOption::MatchCase),
        Self::Option(SearchOption::MatchWholeWord),
        Self::Option(SearchOption::UseRegularExpressions),
        Self::PreserveCase,
        Self::LookIn,
        Self::IncludeExternalItems,
        Self::IncludeMiscellaneousFiles,
        Self::IncludeSubfolders,
        Self::DocumentPart,
        Self::FileTypes,
        Self::AppendResults,
        Self::AppendWindow,
    ];

    /// Returns the choice that commands call `name`, or `None` when there is none.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.name() == name)
    }

    /// Returns what commands and states call the choice.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Text => "text",
            Self::NewText => "newText",
            Self::Option(option) => option.name(),
            Self::PreserveCase => "preserveCase",
            Self::LookIn => "lookIn",
            Self::IncludeExternalItems => "includeExternalItems",
            Self::IncludeMiscellaneousFiles => "includeMiscellaneousFiles",
            Self::IncludeSubfolders => "includeSubfolders",
            Self::DocumentPart => "documentPart",
            Self::FileTypes => "fileTypes",
            Self::AppendResults => "appendResults",
            Self::AppendWindow => "appendWindow",
        }
    }

    /// Returns what the window calls the choice.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Page => "Page",
            Self::Text => "Find",
            Self::NewText => "Replace",
            Self::Option(option) => option.label(),
            Self::PreserveCase => PRESERVE_CASE_LABEL,
            Self::LookIn => "Look in",
            Self::IncludeExternalItems => "Include external items",
            Self::IncludeMiscellaneousFiles => "Include miscellaneous files",
            Self::IncludeSubfolders => "Include subfolders",
            Self::FileTypes => "File types",
            Self::AppendResults => "Append Results",
            // One belongs to the check box above it, and the other is three round buttons that have labels of their own.
            Self::AppendWindow | Self::DocumentPart => "",
        }
    }

    /// Returns whether a check box changes the choice.
    pub(crate) const fn is_check_box(self) -> bool {
        match self {
            Self::Option(_)
            | Self::PreserveCase
            | Self::IncludeExternalItems
            | Self::IncludeMiscellaneousFiles
            | Self::IncludeSubfolders
            | Self::AppendResults => true,
            Self::Page | Self::Text | Self::NewText | Self::LookIn | Self::DocumentPart | Self::FileTypes | Self::AppendWindow => false,
        }
    }

    /// Returns whether `page` shows the choice.
    pub(crate) fn is_on_page(self, page: FindPage) -> bool {
        page == FindPage::Replace || !matches!(self, Self::NewText | Self::PreserveCase)
    }

    /// Returns whether the check box of the choice is on while `choices` say what is looked for and `new_text` is what takes its place. One that does nothing
    /// yet shows its default (FINDFILES-003). Whether results are appended is nothing that a search looks for, so [`crate::find_window::FindWindow::is_on`]
    /// knows it.
    pub(crate) const fn is_on(self, choices: &SearchChoices, new_text: &NewText) -> bool {
        match self {
            Self::Option(option) => choices.query.unguarded().is_on(option),
            Self::PreserveCase => new_text.should_preserve_case,
            Self::IncludeMiscellaneousFiles => choices.should_include_miscellaneous_files,
            Self::IncludeSubfolders => choices.should_include_subfolders,
            Self::Page
            | Self::Text
            | Self::NewText
            | Self::LookIn
            | Self::IncludeExternalItems
            | Self::DocumentPart
            | Self::FileTypes
            | Self::AppendResults
            | Self::AppendWindow => false,
        }
    }

    /// Returns whether the choice does something yet (AGENTS.md rule 30).
    pub(crate) const fn is_implemented(self) -> bool {
        match self {
            Self::Page
            | Self::Text
            | Self::NewText
            | Self::Option(_)
            | Self::PreserveCase
            | Self::LookIn
            | Self::IncludeMiscellaneousFiles
            | Self::IncludeSubfolders
            | Self::DocumentPart
            | Self::FileTypes
            | Self::AppendResults
            | Self::AppendWindow => true,
            Self::IncludeExternalItems => false,
        }
    }

    /// Returns whether the choice counts while the search looks in `look_in`, or in what the user still types, which is taken as folders (FINDFILES-010). The
    /// window has only the choices that count.
    pub(crate) const fn fits(self, look_in: Option<&LookIn>) -> bool {
        match self {
            Self::IncludeExternalItems => matches!(look_in, Some(LookIn::EntireSolution | LookIn::CurrentProject)),
            Self::IncludeMiscellaneousFiles => matches!(look_in, Some(LookIn::EntireSolution)),
            Self::IncludeSubfolders => matches!(look_in, None | Some(LookIn::CurrentDirectory | LookIn::Folders(_))),
            Self::DocumentPart => matches!(look_in, Some(LookIn::CurrentDocument)),
            // Whoever searches the document in front of them means it, whatever its type is.
            Self::FileTypes => !matches!(look_in, Some(LookIn::CurrentDocument)),
            Self::Page | Self::Text | Self::NewText | Self::Option(_) | Self::PreserveCase | Self::LookIn | Self::AppendResults | Self::AppendWindow => true,
        }
    }
}
