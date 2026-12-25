//! The [`DocumentSaveAs`] type.

use std::fmt;

use gpui::App;

/// How writing a document to another file ended that did not fail ([`crate::DocumentView::save_as`]).
pub enum DocumentSaveAs {
    /// The file holds the document's text. Calling this makes the document the one of that file (FILECMD-049).
    Written(Box<dyn FnOnce(&mut App)>),
    /// Nothing was written, because there is a file with another content already and it may not be replaced.
    FileExists,
}

impl fmt::Debug for DocumentSaveAs {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Written(_) => "Written",
            Self::FileExists => "FileExists",
        })
    }
}
