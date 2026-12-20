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
    /// The only parts of the active document that are searched, with what they are called in the results, when it is not all of it (QUICKFIND-017).
    pub(crate) part: Option<(SearchedParts, String)>,
    /// Where in the active document a step begins, in bytes, unless a match is selected there. Without it that is the selection.
    pub(crate) start_at: Option<usize>,
    /// What happens to the focus when a step goes to a match.
    pub(crate) focus: DocumentFocus,
}
