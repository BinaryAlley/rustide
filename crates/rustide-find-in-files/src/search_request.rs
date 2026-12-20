//! The [`SearchRequest`] type.

use rustide_text_search::SearchedParts;
use rustide_user_interface::DocumentFocus;

use crate::search_choices::SearchChoices;

/// What a command that searches or replaces was asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchRequest {
    /// What to look for and where.
    pub(crate) choices: SearchChoices,
    /// Whether the search has nothing to do with the window Find and Replace, like one of the box of Quick Find: nothing of it is kept for the next search
    /// there (QUICKFIND-035).
    pub(crate) is_apart: bool,
    /// The only parts of the text that are searched, with what they are called in the results, when it is not all of it (QUICKFIND-017).
    pub(crate) part: Option<(SearchedParts, String)>,
    /// The identifier of the tool window whose text is searched in place of the active document, if it is one (QUICKFIND-036).
    pub(crate) tool_window: Option<String>,
    /// Whether whoever asks has named [`SearchChoices::document_part`] right now. Then nothing else is searched when that part is not there (FINDFILES-087).
    pub(crate) names_part: bool,
    /// Where in the active document a step begins, in bytes, unless a match is selected there. Without it that is the selection.
    pub(crate) start_at: Option<usize>,
    /// Whether a step is one of a round that visits each match once and then ends (QUICKFIND-035).
    pub(crate) goes_in_rounds: bool,
    /// What happens to the focus when a step goes to a match.
    pub(crate) focus: DocumentFocus,
}
