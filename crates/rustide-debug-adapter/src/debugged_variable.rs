//! The [`DebuggedVariable`] type.

use crate::VariableSetId;

/// A variable of a paused program, or a member of one, as the debugger shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebuggedVariable {
    /// The name.
    pub name: String,
    /// The value, as text in the debugger's words.
    pub value: String,
    /// The name of the value's type.
    pub type_name: String,
    /// The expression that names the variable from its frame, such as `cart.Owner`.
    pub evaluate_name: String,
    /// The set that holds the value's members; `None` when it has none.
    pub members: Option<VariableSetId>,
    /// How many members the set holds, when the debugger tells it.
    pub named_count: Option<u64>,
}
