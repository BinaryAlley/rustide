//! The [`EvaluatedValue`] type.

use crate::VariableSetId;

/// The value of an expression that the debugger evaluated in a paused program, as the debugger shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluatedValue {
    /// The value, as text in the debugger's words.
    pub text: String,
    /// The name of the type of what the value is, which can be a more exact type than that of the expression; `None` when the debugger does not tell it.
    pub type_name: Option<String>,
    /// The set that holds the value's members; `None` when it has none.
    pub members: Option<VariableSetId>,
    /// How many members the set holds, when the debugger tells it.
    pub named_count: Option<u64>,
}
