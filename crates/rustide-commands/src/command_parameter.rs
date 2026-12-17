//! The [`CommandParameter`] type.

use crate::ParameterKind;

/// One input of a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommandParameter {
    /// The name arguments use, such as `path`.
    pub name: &'static str,
    /// What the input is, in a sentence.
    pub description: &'static str,
    /// What the input holds.
    pub kind: ParameterKind,
    /// Whether the command needs it.
    pub is_required: bool,
}
