//! The [`OutputLimits`] type.

/// How much an output keeps (OUTPUT-042). When either limit is passed, the oldest lines go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputLimits {
    /// The most lines.
    pub maximum_line_count: usize,
    /// The most bytes of text. What is known of the lines comes on top of it.
    pub maximum_byte_count: usize,
}

impl Default for OutputLimits {
    fn default() -> Self {
        Self { maximum_line_count: 1_000_000, maximum_byte_count: 256 * 1024 * 1024 }
    }
}
