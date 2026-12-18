//! The [`OutputMessage`] type.

use crate::{FilePlace, Severity};

/// What is known of a text in the output that is a message, such as a compiler's error.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OutputMessage {
    /// How serious it is.
    pub severity: Severity,
    /// The place it names, if it names one.
    pub place: Option<FilePlace>,
}
