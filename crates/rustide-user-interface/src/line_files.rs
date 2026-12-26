//! The [`LineFiles`] type.

use std::{fmt, path::PathBuf, sync::Arc};

/// Says which file a line of a text belongs to, such as the one that a message in an output is about (OUTPUT-063). It is about the text as it was when it was
/// made, and can go along to a background thread.
#[derive(Clone)]
pub struct LineFiles(Arc<dyn Fn(usize) -> Option<PathBuf> + Send + Sync>);

impl fmt::Debug for LineFiles {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("LineFiles").finish_non_exhaustive()
    }
}

impl LineFiles {
    /// Creates it with `file_of`, which returns the file of the line with an index, counted from 0, or `None` for a line that belongs to none.
    pub fn new(file_of: impl Fn(usize) -> Option<PathBuf> + Send + Sync + 'static) -> Self {
        Self(Arc::new(file_of))
    }

    /// Returns the file that the line at `index`, counted from 0, belongs to, or `None` when it belongs to none.
    pub fn file_of(&self, index: usize) -> Option<PathBuf> {
        (self.0)(index)
    }
}
