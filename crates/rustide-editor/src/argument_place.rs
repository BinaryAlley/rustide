//! The [`ArgumentPlace`] type.

/// Which argument of a call the caret stands in, and what is known about the arguments from the text alone (PARAMINFO-007, PARAMINFO-009).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArgumentPlace {
    /// The index of the argument that the caret stands in.
    pub index: usize,
    /// The arguments between the brackets, each with its name if it has one; none when there is nothing between the brackets. An empty place behind a comma
    /// is an argument too, because one is about to be written there. Where the closing bracket is missing, they go as far as the one with the caret.
    pub names: Vec<Option<ArgumentName>>,
}

/// The name that an argument begins with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgumentName {
    /// The name, without the sign behind it.
    pub text: String,
    /// The sign behind it.
    pub sign: ArgumentSign,
}

/// What stands behind an [`ArgumentName`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgumentSign {
    /// `name: value`, which names a parameter.
    Colon,
    /// `Name = value`, which sets a property of an attribute, and is an assignment elsewhere.
    Equals,
}
