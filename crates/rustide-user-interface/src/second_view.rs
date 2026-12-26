//! The [`SecondView`] type.

use crate::DocumentEntry;

/// A view of an open file inside the tab of something else, as a comparison shows the file at its right. It shows the document's own text, and is a view of its
/// own with a caret, a scroll position and marks.
#[derive(Debug, Clone)]
pub struct SecondView {
    /// The view, as the entry of a tab would have it. Its path is that of the file.
    pub entry: DocumentEntry,
    /// Whether it has the keyboard while its tab is the active one, so that commands act at its caret.
    pub has_keyboard: bool,
}
