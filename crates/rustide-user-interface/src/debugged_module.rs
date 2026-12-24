//! The [`DebuggedModule`] type.

use std::path::PathBuf;

/// A module that the debugged program has loaded, as [`crate::DebugService`] tells it to whoever subscribes to the service. The path is a word of another
/// program: nothing is opened by it before it was checked (DEBUGRUN-081), and nothing tells it to an agent (DEBUGRUN-082).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebuggedModule {
    /// The module's file.
    pub path: PathBuf,
    /// Whether the debugger has found symbols for it; `None` when it does not say.
    pub has_symbols: Option<bool>,
    /// Whether it is the program itself that was started, and not a library.
    pub is_program: bool,
    /// The name of the project whose program is debugged.
    pub project_name: String,
}
