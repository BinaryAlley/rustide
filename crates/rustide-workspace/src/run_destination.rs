//! The [`RunDestination`] type.

use rustide_debug_adapter::SourceFile;

/// A place in the source that a debugged program is to run to, once (DEBUGRUN-120). It is no breakpoint of the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunDestination {
    /// The source file.
    pub source: SourceFile,
    /// The line that the place has in the debugged program, counted from one.
    pub line: u32,
    /// Whether neither breakpoints nor thrown exceptions pause the program on the way (DEBUGRUN-121).
    pub is_forced: bool,
}
