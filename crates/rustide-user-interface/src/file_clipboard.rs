//! The [`FileClipboard`] trait, the [`SystemFileClipboard`] of the desktop and the [`LocalFileClipboard`] of this program alone.

use std::{fmt, io, sync::Arc};

use gpui::{App, Global};
use parking_lot::Mutex;
use rustide_platform::{ClipboardMark, CopiedFiles, clipboard_mark, empty_clipboard, files_on_clipboard, put_files_on_clipboard};

/// The clipboard as far as it holds files and folders (FILEOP-120).
///
/// Only the desktop program hands in the one of the desktop, in its `main`, with [`FileClipboardInUse::set`]. Without that the files stay in a
/// [`LocalFileClipboard`], so that no test and no program without a window ever changes what the user has copied. Everything but [`Self::mark`] can wait for
/// other programs, so it is called on a background thread. It fails for moments while another program uses the clipboard, so it is worth trying again.
pub trait FileClipboard: fmt::Debug + Send + Sync {
    /// Puts `files` on the clipboard instead of what is there. Returns the mark that it has from then on.
    ///
    /// # Errors
    ///
    /// Returns why the clipboard did not take them.
    fn put(&self, files: &CopiedFiles) -> io::Result<ClipboardMark>;

    /// Returns the files on the clipboard, or `None` when it holds something else or nothing.
    ///
    /// # Errors
    ///
    /// Returns why the clipboard could not be read.
    fn files(&self) -> io::Result<Option<CopiedFiles>>;

    /// Returns the mark of what the clipboard holds now, which is another one once something else was put there. This is quick.
    fn mark(&self) -> ClipboardMark;

    /// Empties the clipboard if it still has the mark `mark`.
    ///
    /// # Errors
    ///
    /// Returns why it could not be emptied.
    fn empty(&self, mark: ClipboardMark) -> io::Result<()>;
}

/// The clipboard of the desktop.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemFileClipboard;

impl FileClipboard for SystemFileClipboard {
    fn put(&self, files: &CopiedFiles) -> io::Result<ClipboardMark> {
        put_files_on_clipboard(files)
    }

    fn files(&self) -> io::Result<Option<CopiedFiles>> {
        files_on_clipboard()
    }

    fn mark(&self) -> ClipboardMark {
        clipboard_mark()
    }

    fn empty(&self, mark: ClipboardMark) -> io::Result<()> {
        empty_clipboard(mark)
    }
}

/// A clipboard that only this program knows.
#[derive(Debug, Default)]
pub struct LocalFileClipboard {
    /// What it holds, and how often that has changed.
    held: Mutex<(Option<CopiedFiles>, u64)>,
}

impl LocalFileClipboard {
    /// Puts `files`, or nothing, there and returns the new mark.
    fn replace(&self, files: Option<CopiedFiles>) -> ClipboardMark {
        let mut held = self.held.lock();
        let number = held.1.wrapping_add(1);
        *held = (files, number);
        ClipboardMark::new(number)
    }
}

impl FileClipboard for LocalFileClipboard {
    fn put(&self, files: &CopiedFiles) -> io::Result<ClipboardMark> {
        Ok(self.replace(Some(files.clone())))
    }

    fn files(&self) -> io::Result<Option<CopiedFiles>> {
        Ok(self.held.lock().0.clone())
    }

    fn mark(&self) -> ClipboardMark {
        ClipboardMark::new(self.held.lock().1)
    }

    fn empty(&self, mark: ClipboardMark) -> io::Result<()> {
        if self.mark() == mark {
            self.replace(None);
        }
        Ok(())
    }
}

/// The clipboard that files are copied to in this application.
#[derive(Debug)]
pub struct FileClipboardInUse {
    /// The clipboard.
    clipboard: Arc<dyn FileClipboard>,
    /// Whether [`Self::set`] was called.
    is_handed_in: bool,
}

impl Default for FileClipboardInUse {
    fn default() -> Self {
        Self { clipboard: Arc::new(LocalFileClipboard::default()), is_handed_in: false }
    }
}

impl Global for FileClipboardInUse {}

impl FileClipboardInUse {
    /// Lets files be copied to `clipboard` from now on.
    pub fn set(app: &mut App, clipboard: Arc<dyn FileClipboard>) {
        app.set_global(Self { clipboard, is_handed_in: true });
    }

    /// Returns the clipboard.
    pub fn of(app: &mut App) -> Arc<dyn FileClipboard> {
        Arc::clone(&app.default_global::<Self>().clipboard)
    }

    /// Returns the clipboard, unless nobody has handed one in or copied a file yet.
    pub fn known(app: &App) -> Option<Arc<dyn FileClipboard>> {
        app.try_global::<Self>().map(|in_use| Arc::clone(&in_use.clipboard))
    }

    /// Returns whether a clipboard was handed in, so that this program has a desktop.
    pub fn is_handed_in(app: &App) -> bool {
        app.try_global::<Self>().is_some_and(|in_use| in_use.is_handed_in)
    }
}

#[cfg(test)]
#[path = "../tests/unit/file_clipboard.rs"]
mod tests;
