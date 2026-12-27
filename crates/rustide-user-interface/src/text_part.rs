//! The [`TextPart`] type.

use crate::{DocumentEntry, JoinedText, TextSurfaceHandle};

/// What an agent is told that wants to search in a tab whose texts it cannot search ([`crate::DocumentView::text_parts`]). It is the same whether or not the
/// files are open to the agent, so it tells nothing about them (COMPARE-105, GITLINK-041).
pub const SEARCH_CLOSED_TO_AGENTS: &str = "This did not run. AI agents cannot search in a comparison or in a text with notes beside its lines.";

/// What an agent reads in place of what was searched for or found there.
pub(crate) const WITHHELD_SEARCH: &str =
    "The text is not shown, because it comes from a search in a comparison or in a text with notes beside its lines, in which AI agents cannot search.";

/// One of several texts that a document tab shows beside each other, such as the sides of a comparison ([`crate::DocumentView::text_parts`]).
#[derive(Debug, Clone)]
pub struct TextPart {
    /// What the text is called among those of the tab, such as "left".
    pub name: &'static str,
    /// What shows it, for features that mark it or put a box over it.
    pub surface: TextSurfaceHandle,
    /// What changes the text, or `None` when nobody can.
    pub changes: Option<DocumentEntry>,
    /// The lines of another text that are shown between those of this one, or `None` when this one is shown alone.
    pub joined: Option<JoinedText>,
}
