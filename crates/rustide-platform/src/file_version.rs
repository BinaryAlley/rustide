//! The [`FileVersion`] type.

use std::{fs::File, io, sync::Arc, time::SystemTime};

/// What a file held at one time, and when it was written last.
///
/// Cloning a version is cheap: clones share the content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileVersion {
    /// What the file held.
    content: Arc<[u8]>,
    /// When it was written last.
    modified: SystemTime,
}

impl FileVersion {
    /// Reads `file` to its end.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when it cannot be read.
    pub(crate) fn read(mut file: &File) -> io::Result<Self> {
        let mut content = Vec::new();
        io::copy(&mut file, &mut content)?;
        Ok(Self { content: content.into(), modified: file.metadata()?.modified()? })
    }

    /// Returns what the file held.
    pub fn content(&self) -> &[u8] {
        &self.content
    }

    /// Returns when the file was written last.
    pub const fn modified(&self) -> SystemTime {
        self.modified
    }
}
