//! The [`RectangleEditing`] type.

/// How a rectangle of lines and columns that is selected is edited (EDITOR-144).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RectangleEditing {
    /// As a caret on each of its lines, which go on by themselves (EDITOR-103).
    #[default]
    Carets,
    /// As one box, which is copied and pasted as a block and which a movement of the caret leaves.
    Box,
}
