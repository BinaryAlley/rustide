//! The [`CopyId`] type.

/// A document whose unsaved changes a [`RecoveryStore`](crate::RecoveryStore) keeps, as long as that lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CopyId(u64);

impl CopyId {
    /// Creates the id with the number `number`.
    pub(crate) const fn new(number: u64) -> Self {
        Self(number)
    }

    /// Returns the number.
    pub(crate) const fn get(self) -> u64 {
        self.0
    }
}
