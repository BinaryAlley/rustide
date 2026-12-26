//! The [`EvaluatedValue`] type.

use crate::VariableSetId;

/// The value of an expression that the debugger evaluated in a paused program, as the debugger shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluatedValue {
    /// The value, as text in the debugger's words.
    pub text: String,
    /// The set that holds the value's members; `None` when it has none.
    pub members: Option<VariableSetId>,
    /// How many members the set holds, when the debugger tells it.
    pub named_count: Option<u64>,
}
