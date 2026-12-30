//! The [`ClipboardMark`] type.

/// Stands for what the clipboard holds at one moment. Two that are equal say that nothing was put on the clipboard in between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipboardMark(u64);

impl ClipboardMark {
    /// Creates the mark with the number `number`, which the clipboard has not had for other contents.
    pub const fn new(number: u64) -> Self {
        Self(number)
    }
}
