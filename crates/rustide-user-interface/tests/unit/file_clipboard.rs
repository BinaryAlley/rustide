//! Unit tests for [`LocalFileClipboard`] and [`FileClipboardInUse`]. The clipboard of the desktop belongs to whoever sits at the computer, so nothing here
//! touches it.

use std::{path::PathBuf, sync::Arc};

use gpui::TestAppContext;
use rustide_platform::{ClipboardMark, CopiedFiles};

use crate::{FileClipboard as _, FileClipboardInUse, LocalFileClipboard};

/// Returns the file `name`, cut or copied.
fn file(name: &str, is_cut: bool) -> CopiedFiles {
    CopiedFiles { paths: vec![PathBuf::from(name)], is_cut }
}

/// Covers FILEOP-121: whoever put something there can tell that something else came after it.
#[test]
fn put_when_something_else_is_there_should_replace_it_and_change_the_mark() {
    // Arrange
    let clipboard = LocalFileClipboard::default();
    let first = clipboard.put(&file("a", true)).expect("it takes everything");
    let mark_of_first = clipboard.mark();

    // Act
    let second = clipboard.put(&file("b", false)).expect("it takes everything");

    // Assert
    assert_eq!(first, mark_of_first);
    assert_ne!(first, second);
    assert_eq!(clipboard.mark(), second);
    assert_eq!(clipboard.files().expect("it can be read"), Some(file("b", false)));
}

/// Covers FILEOP-121: Esc empties the clipboard, but never takes away what was put there since.
#[test]
fn empty_when_the_mark_is_an_older_one_should_leave_what_is_there() {
    // Arrange
    let clipboard = LocalFileClipboard::default();
    let first = clipboard.put(&file("a", true)).expect("it takes everything");
    let second = clipboard.put(&file("b", true)).expect("it takes everything");

    // Act
    clipboard.empty(first).expect("it can be emptied");
    let after_the_older_one = clipboard.files().expect("it can be read");
    clipboard.empty(second).expect("it can be emptied");

    // Assert
    assert_eq!(after_the_older_one, Some(file("b", true)));
    assert_eq!(clipboard.files().expect("it can be read"), None);
    assert_ne!(clipboard.mark(), second);
}

/// Covers FILEOP-120: without one handed in, the same local clipboard answers each time.
#[test]
fn of_when_none_was_handed_in_should_keep_the_files_in_this_program() {
    // Arrange
    let context = TestAppContext::single();
    let put = context.update(FileClipboardInUse::of).put(&file("a", false)).expect("it takes everything");

    // Act
    let (mark, files) = context.update(|app| {
        let clipboard = FileClipboardInUse::of(app);
        (clipboard.mark(), clipboard.files())
    });

    // Assert
    assert_eq!(mark, put);
    assert_eq!(files.expect("it can be read"), Some(file("a", false)));
}

#[test]
fn of_when_one_was_handed_in_should_return_it() {
    // Arrange
    let context = TestAppContext::single();
    let own = Arc::new(LocalFileClipboard::default());
    let handed_in = Arc::clone(&own);

    // Act
    context.update(|app| FileClipboardInUse::set(app, handed_in));
    let put = context.update(FileClipboardInUse::of).put(&file("a", false)).expect("it takes everything");

    // Assert
    assert_eq!(own.mark(), put);
    assert_ne!(put, ClipboardMark::new(0));
}
