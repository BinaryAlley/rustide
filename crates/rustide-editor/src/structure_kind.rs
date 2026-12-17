//! The [`StructureKind`] type.

/// What a structure region is: a block a user can collapse, a list that only gets a structure guide, a statement
/// spread over several lines, or a preprocessor block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StructureKind {
    /// A block in braces: collapsible, with a structure guide (EDITOR-013, EDITOR-020).
    Block,
    /// A parenthesized list spread over several lines, such as parameters or arguments: a structure guide only
    /// (EDITOR-020).
    List,
    /// A statement spread over several lines by its parenthesized list, such as a call whose arguments are on lines of
    /// their own: collapsible, without a guide of its own (EDITOR-088).
    Statement,
    /// A preprocessor block, from a `#region` or `#if` line through its `#endregion` or `#endif` line: collapsible,
    /// without a guide (EDITOR-089 to EDITOR-091).
    Directive,
}

impl StructureKind {
    /// Returns the characters that open and close a region of this kind.
    pub const fn delimiters(self) -> (char, char) {
        match self {
            Self::Block => ('{', '}'),
            Self::List | Self::Statement => ('(', ')'),
            Self::Directive => ('#', '#'),
        }
    }

    /// Returns whether a user can collapse a region of this kind.
    pub const fn is_collapsible(self) -> bool {
        match self {
            Self::Block | Self::Statement | Self::Directive => true,
            Self::List => false,
        }
    }

    /// Returns whether a region of this kind gets a structure guide (EDITOR-020, EDITOR-088, EDITOR-091).
    pub const fn has_guide(self) -> bool {
        match self {
            Self::Block | Self::List => true,
            Self::Statement | Self::Directive => false,
        }
    }
}
