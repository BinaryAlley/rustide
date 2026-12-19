//! The [`DocumentFocus`] type.

/// What happens to the focus when a document becomes the active one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocumentFocus {
    /// It moves into the document, where the user goes on working.
    Moves,
    /// It stays where it is, such as in a list whose rows the user goes through while the document beside it shows each of them.
    Stays,
}
