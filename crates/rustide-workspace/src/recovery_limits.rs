//! The [`RecoveryLimits`] type.

/// How much a [`RecoveryStore`](crate::RecoveryStore) keeps (RECOVER-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveryLimits {
    /// The longest text of one document, in bytes.
    pub document_bytes: usize,
    /// The length of the texts of all documents together, in bytes.
    pub total_bytes: usize,
    /// How many documents.
    pub copies: usize,
}

impl Default for RecoveryLimits {
    fn default() -> Self {
        Self { document_bytes: 64 << 20, total_bytes: 512 << 20, copies: 4_096 }
    }
}
