//! The [`DocumentVisibility`] type.

/// Whether a document is on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentVisibility {
    /// It is: it is the active document, with or without a window.
    Shown,
    /// Another document is.
    Hidden,
}
