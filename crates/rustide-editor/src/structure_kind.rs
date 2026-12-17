//! The [`StructureKind`] type.

/// What a structure region is: a block a user can collapse, or a list that only gets a structure guide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StructureKind {
    /// A block in braces: collapsible, with a structure guide (EDITOR-013, EDITOR-020).
    Block,
    /// A parenthesized list spread over several lines, such as parameters or arguments: a structure guide only
    /// (EDITOR-020).
    List,
}

impl StructureKind {
    /// Returns the characters that open and close a region of this kind.
    pub const fn delimiters(self) -> (char, char) {
        match self {
            Self::Block => ('{', '}'),
            Self::List => ('(', ')'),
        }
    }
}
