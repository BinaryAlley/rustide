//! The [`HeapBlock`] type.

use crate::{ObjectAddress, ToldGeneration, ToldObject, ToldRoot, ToldStaticField, ToldType, ToldWeakPair};

/// Some of what a .NET runtime has told of its heap, as much as it told at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeapBlock {
    /// Some types. The same one can be told more than once.
    Types(Vec<ToldType>),
    /// The next objects.
    Objects(Vec<ToldObject>),
    /// Where the next references lead to. Which object they are from follows from [`ToldObject::reference_count`].
    References(Vec<ObjectAddress>),
    /// Some roots.
    Roots(Vec<ToldRoot>),
    /// Some static fields.
    StaticFields(Vec<ToldStaticField>),
    /// Some entries of weak tables.
    WeakPairs(Vec<ToldWeakPair>),
    /// A stretch of the heap.
    Generation(ToldGeneration),
}
