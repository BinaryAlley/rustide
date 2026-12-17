//! The [`CopiedText`] type.

/// Text copied or cut from the editor, and whether it is a whole line: copying with nothing selected copies the
/// caret's line, and pasting such a line with nothing selected puts it above the caret's line.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CopiedText {
    /// The text.
    pub text: String,
    /// Whether it is a whole line, copied with nothing selected.
    pub is_whole_line: bool,
}
