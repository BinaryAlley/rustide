//! The [`VariableScope`] type.

use crate::VariableSetId;

/// A group of variables that a frame of a paused program can see, such as its local variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableScope {
    /// The scope's name, in the debugger's words.
    pub name: String,
    /// The set that holds the scope's variables; `None` when it has none.
    pub variables: Option<VariableSetId>,
    /// How many variables the set holds, when the debugger tells it.
    pub named_count: Option<u64>,
}
