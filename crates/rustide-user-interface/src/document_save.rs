//! The [`DocumentSave`] type.

use rustide_workspace::FileMark;

/// How saving a document ended that did not fail ([`crate::DocumentView::save_over`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentSave {
    /// The file holds the document's text.
    Saved,
    /// Nothing was written, because another program has changed the file since the document was opened, loaded or saved: it holds a content with this mark now,
    /// about which nobody has decided (OUTSIDE-040).
    ChangedOnDisk(FileMark),
}
