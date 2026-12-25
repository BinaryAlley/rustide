//! The [`HeapType`] and [`HeapStaticField`] types.

use rustide_heap_snapshot::TypeNumber;
use rustide_process_diagnostics::RuntimeTypeId;

/// A type of the objects in a snapshot, as the runtime tells of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeapType {
    /// The number by which the runtime knows it.
    pub id: RuntimeTypeId,
    /// Its name in the runtime's way of writing, in one line, or `None` when the runtime did not tell it. The program chose it. [`HeapTypeName`] writes it as
    /// in C# (MEMPROF-053).
    ///
    /// [`HeapTypeName`]: crate::HeapTypeName
    pub name: Option<String>,
    /// Whether it is a type of arrays.
    pub is_array: bool,
    /// Whether it is a type of delegates.
    pub is_delegate: bool,
    /// Whether its objects have a finalizer.
    pub has_finalizer: bool,
}

/// A static field that holds an object of a snapshot (MEMPROF-058).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeapStaticField {
    /// Its name in one line. The program chose it.
    pub name: String,
    /// The type that the runtime tells with it, when the snapshot has that.
    pub type_number: Option<TypeNumber>,
}
