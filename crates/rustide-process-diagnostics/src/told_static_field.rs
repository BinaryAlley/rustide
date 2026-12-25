//! The [`ToldStaticField`] type.

use crate::{ObjectAddress, RuntimeTypeId};

/// A static field that holds an object, as a .NET runtime tells of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToldStaticField {
    /// The object that it holds.
    pub object: ObjectAddress,
    /// The type that declares it, not that of its value.
    pub type_id: RuntimeTypeId,
    /// Its name, of at most [`MAXIMUM_NAME_LENGTH`](crate::ToldType::MAXIMUM_NAME_LENGTH) characters.
    pub name: String,
    /// Whether each thread has its own value. The runtime does not tell this of every such field (MEMPROF-058).
    pub is_of_thread: bool,
}
