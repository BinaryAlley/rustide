//! The [`OutputViewport`] type.

/// How much of an output fits on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutputViewport {
    /// The rows, with the part of the last one that is cut off.
    pub rows: f32,
    /// The whole columns.
    pub columns: usize,
}

impl Default for OutputViewport {
    /// Returns what is taken for the size while no window shows the output.
    fn default() -> Self {
        Self { rows: 10.0, columns: 80 }
    }
}
