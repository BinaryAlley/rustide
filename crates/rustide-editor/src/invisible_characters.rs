//! The [`InvisibleCharacters`] type.

/// Which characters that cannot be seen by themselves an editor shows (specs/editor/invisible-characters.md).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct InvisibleCharacters {
    /// Whether spaces and tabs have marks (INVISCHAR-001).
    pub should_show_white_space: bool,
}
