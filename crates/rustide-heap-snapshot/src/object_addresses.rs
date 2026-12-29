//! The [`ObjectAddresses`] type.

use crate::NumberArray;

/// The address of each object of a snapshot by its number. The numbering of the objects and whoever keeps the snapshot share them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ObjectAddresses(NumberArray<u64>);

impl ObjectAddresses {
    /// Creates the addresses, which have to rise. [`HeapObjectsBuffer::new`](crate::HeapObjectsBuffer::new) checks that.
    pub fn new(addresses: impl Into<NumberArray<u64>>) -> Self {
        Self(addresses.into())
    }

    /// Returns the addresses in their order.
    pub fn as_slice(&self) -> &[u64] {
        &self.0
    }
}
