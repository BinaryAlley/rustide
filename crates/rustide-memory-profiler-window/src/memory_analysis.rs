//! The [`MemoryAnalysis`] type.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// What a document says while there is no session (MEMPROF-004).
pub(crate) const NO_SESSION: &str = "No program is being profiled.";

/// What one document of the Memory Profiler is about: a memory session, or none yet. It knows nothing of windows.
#[derive(Debug)]
pub(crate) struct MemoryAnalysis {
    /// The identifier of its document.
    path: PathBuf,
}

impl MemoryAnalysis {
    /// Creates the analysis of the document `path`, without a session.
    pub(crate) const fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Returns the identifier of its document.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Returns what a person sees of the document (MEMPROF-141).
    pub(crate) fn state(&self) -> Value {
        json!({ "document": self.path.to_string_lossy(), "message": NO_SESSION, "session": null, "snapshots": [] })
    }
}
