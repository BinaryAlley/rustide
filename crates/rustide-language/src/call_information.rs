//! The [`CallInformation`] type.

use rustide_text::ByteOffset;

use crate::DescriptionPart;

/// What a language service tells about the call around the caret (PARAMINFO-014). The places are in the text that was asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallInformation {
    /// Where the called expression begins.
    pub start: ByteOffset,
    /// Where the opening bracket is, behind the start.
    pub open: ByteOffset,
    /// Whether it is an attribute, in which `Name = value` is no argument of the constructor (PARAMINFO-015).
    pub is_attribute: bool,
    /// The index of the overload that a finished call calls, or `None` when that is not known.
    pub called: Option<usize>,
    /// What can be called, in the order in which the box goes through it (PARAMINFO-009).
    pub overloads: Vec<CallOverload>,
}

/// One overload of a [`CallInformation`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallOverload {
    /// The signature up to its first parameter, with the opening bracket.
    pub before_parameters: Vec<DescriptionPart>,
    /// The parameters, which the box separates by commas.
    pub parameters: Vec<CallParameter>,
    /// The signature behind its last parameter, with the closing bracket.
    pub after_parameters: Vec<DescriptionPart>,
    /// The summary of its documentation, empty when it has none.
    pub documentation: Vec<DescriptionPart>,
}

/// One parameter of a [`CallOverload`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallParameter {
    /// Its name, as a named argument writes it.
    pub name: String,
    /// How the signature shows it, with its type and its default.
    pub parts: Vec<DescriptionPart>,
    /// Whether it takes all arguments from its place on.
    pub takes_rest: bool,
    /// What the documentation says about it, empty when that says nothing.
    pub documentation: Vec<DescriptionPart>,
}
