//! The [`TextPart`] type.

use crate::{DocumentEntry, JoinedText, TextSurfaceHandle};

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
