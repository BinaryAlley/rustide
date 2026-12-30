//! The [`FakeFileClipboard`] type.

use std::{
    io,
    sync::atomic::{AtomicUsize, Ordering},
};

use rustide_platform::{ClipboardMark, CopiedFiles};

use crate::{FileClipboard, LocalFileClipboard};

/// A clipboard of the test alone that counts how often its files are read, which can wait for other programs.
#[derive(Debug, Default)]
pub struct FakeFileClipboard {
    /// What it holds.
    held: LocalFileClipboard,
    /// How often its files were read.
    read_count: AtomicUsize,
}

impl FakeFileClipboard {
    /// Returns how often its files were read.
    pub fn read_count(&self) -> usize {
        self.read_count.load(Ordering::SeqCst)
    }
}

impl FileClipboard for FakeFileClipboard {
    fn put(&self, files: &CopiedFiles) -> io::Result<ClipboardMark> {
        self.held.put(files)
    }

    fn files(&self) -> io::Result<Option<CopiedFiles>> {
        self.read_count.fetch_add(1, Ordering::SeqCst);
        self.held.files()
    }

    fn mark(&self) -> ClipboardMark {
        self.held.mark()
    }

    fn empty(&self, mark: ClipboardMark) -> io::Result<()> {
        self.held.empty(mark)
    }
}
