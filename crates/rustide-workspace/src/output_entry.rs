//! The [`OutputEntry`] type.

use crate::OutputMessage;

/// Text that a feature writes to its output at once, with what it knows of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputEntry {
    /// The text, of one line or more.
    pub text: String,
    /// The number of the project the text belongs to, which each of its lines then starts with (BUILD-046).
    pub project_number: Option<u32>,
    /// What is known of the text when it is a message. It holds for each of its lines (OUTPUT-051).
    pub message: Option<OutputMessage>,
}
