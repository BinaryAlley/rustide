//! The [`ComparedVersion`] type.

use std::time::SystemTime;

use gpui::SharedString;

use crate::ComparedContent;

/// One of the two versions of a file that a question shows beside each other ([`crate::VersionComparison`]).
#[derive(Debug, Clone)]
pub struct ComparedVersion {
    /// What it is, such as "The file as it is now". The shell adds the date and time, and what the text is written in when only that differs.
    pub heading: SharedString,
    /// When it was written.
    pub modified: SystemTime,
    /// How many bytes it has.
    pub size: u64,
    /// What it holds.
    pub content: ComparedContent,
}
