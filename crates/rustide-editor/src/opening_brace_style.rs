//! The [`OpeningBraceStyle`] type.

/// Where a language puts the `{` that opens a block, which Enter between braces follows (EDITOR-127). A language gives
/// the editor its style along with its pairs; without one, the `{` stays where it was typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum OpeningBraceStyle {
    /// The `{` stays at the end of the line it was typed on, after the statement it opens a block for.
    #[default]
    EndOfLine,
    /// The `{` stands on a line of its own, in the same column as its `}`: Enter between braces moves a `{` that follows
    /// other text to a line of its own.
    OwnLine,
}
