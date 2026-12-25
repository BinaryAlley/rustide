//! The [`RunPlace`] type.

use std::path::PathBuf;

use rustide_workspace::SourcePosition;

/// A place in the source that a debugged program is to run to, once, as [`crate::DebugService::run_to`] and [`crate::DebugService::begin_to`] take it
/// (DEBUGRUN-120, DEBUGRUN-121).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunPlace {
    /// The file, written plainly.
    pub path: PathBuf,
    /// Where the statement begins in the text as it is now.
    pub start: SourcePosition,
    /// Whether neither breakpoints nor thrown exceptions pause the program on the way.
    pub is_forced: bool,
}
