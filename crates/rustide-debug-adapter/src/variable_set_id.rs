//! The [`VariableSetId`] type.

use std::num::NonZeroU32;

/// The debugger's name for a set of variables of a paused program: those of a scope, or the members of a value. It holds until the program runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct VariableSetId(NonZeroU32);

impl VariableSetId {
    /// Returns the set that the debugger names with `reference`; `None` for zero, with which the protocol says that there are no variables.
    pub fn from_reference(reference: u32) -> Option<Self> {
        NonZeroU32::new(reference).map(Self)
    }

    /// Returns the number the debugger knows the set by.
    pub const fn get(self) -> u32 {
        self.0.get()
    }
}

#[cfg(test)]
#[path = "../tests/unit/variable_set_id.rs"]
mod tests;
