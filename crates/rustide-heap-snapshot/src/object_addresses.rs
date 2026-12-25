//! The [`ObjectAddresses`] type.

/// The address of each object of a snapshot by its number. The numbering of the objects and whoever keeps the snapshot share them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ObjectAddresses(Vec<u64>);

impl ObjectAddresses {
    /// Creates the addresses, which have to rise. [`HeapObjectsBuffer::new`](crate::HeapObjectsBuffer::new) checks that.
    pub const fn new(addresses: Vec<u64>) -> Self {
        Self(addresses)
    }

    /// Returns the addresses in their order.
    pub fn as_slice(&self) -> &[u64] {
        &self.0
    }
}
