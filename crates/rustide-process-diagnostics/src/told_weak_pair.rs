//! The [`ToldWeakPair`] type.

use crate::ObjectAddress;

/// An entry of a `ConditionalWeakTable`, whose value is held by its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToldWeakPair {
    /// The object that holds the other.
    pub key: ObjectAddress,
    /// The object that is held.
    pub value: ObjectAddress,
}
