//! Unit tests for [`DeletionListener`], which is called as Windows calls it.
#![expect(unsafe_code, reason = "Rust can only call a type of Windows as unsafe code")]

use std::{fs, os::windows::ffi::OsStrExt as _, path::Path, sync::Arc};

use parking_lot::Mutex;
use windows::{
    Win32::UI::Shell::{IFileOperationProgressSink, IShellItem, SHCreateItemFromParsingName, TSF_DELETE_RECYCLE_IF_POSSIBLE},
    core::{HRESULT, PCWSTR, Result as ComponentResult},
};

use crate::{
    component_use::ComponentUse,
    recycle_bin::windows::deletion_listener::{DeletionListener, ShellReport},
};

/// Returns the item of the shell for the file at `path`.
///
/// # Errors
///
/// Returns the error of Windows.
fn item_at(path: &Path) -> ComponentResult<IShellItem> {
    let text: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the text ends with zero and lives until the call returns.
    unsafe { SHCreateItemFromParsingName(PCWSTR(text.as_ptr()), None) }
}

/// Covers FILEOP-053: the shell goes on only with an item for which there is a recycle bin, and only while somebody waits for it.
#[test]
fn pre_delete_item_when_the_item_would_be_lost_or_nobody_waits_should_stop_the_shell() {
    let possible = TSF_DELETE_RECYCLE_IF_POSSIBLE.0.cast_unsigned();
    for (case, flags, is_question, is_given_up, goes_on) in [
        ("there is a bin", possible | 2, false, false, true),
        ("there is none", 2, false, false, false),
        ("only a question", possible, true, false, false),
        ("too late", possible, false, true, false),
    ] {
        // Arrange
        let report = Arc::new(Mutex::new(ShellReport { is_given_up, ..ShellReport::default() }));
        let listener: IFileOperationProgressSink = DeletionListener::new(Arc::clone(&report), is_question).into();

        // Act
        // SAFETY: the listener does not look at the item, which may be missing.
        let answer = unsafe { listener.PreDeleteItem(flags, None::<&IShellItem>) };

        // Assert
        assert_eq!(answer.is_ok(), goes_on, "{case}");
        assert_eq!(report.lock().has_bin, Some(flags & possible != 0), "{case}");
        assert_eq!(report.lock().place, None, "{case}");
    }
}

/// Covers FILEOP-052 and FILEOP-053: the item has a place in the bin only when the shell names a new item; without one it was deleted for good.
#[test]
fn post_delete_item_when_called_should_report_where_the_new_item_is() {
    // Arrange
    let _component_use = ComponentUse::start().expect("components can be used");
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let path = root.path().join("notes.txt");
    fs::write(&path, "text").expect("the file can be written");
    let new_item = item_at(&path).expect("the shell knows the file");

    for (given, is_expected) in [(Some(&new_item), true), (None, false)] {
        let report = Arc::new(Mutex::new(ShellReport::default()));
        let listener: IFileOperationProgressSink = DeletionListener::new(Arc::clone(&report), false).into();

        // Act
        // SAFETY: the items live until the call returns.
        let answer = unsafe { listener.PostDeleteItem(0, None::<&IShellItem>, HRESULT(0), given) };

        // Assert
        assert!(answer.is_ok(), "{answer:?}");
        let place = report.lock().place.clone();
        assert_eq!(place.is_some(), is_expected);
        assert_eq!(place.is_some_and(|found| found.file_name() == path.file_name()), is_expected);
    }
}

/// Covers FILEOP-052: the shell tells of much that is no deletion, and an error there would stop it in the middle.
#[test]
#[expect(clippy::multiple_unsafe_ops_per_block, reason = "fourteen calls are safe for the same reason, and a block for each would hide what is tested")]
fn listener_when_the_shell_tells_of_something_else_should_let_it_go_on() {
    // Arrange
    let report = Arc::new(Mutex::new(ShellReport::default()));
    let listener: IFileOperationProgressSink = DeletionListener::new(Arc::clone(&report), false).into();
    let (item, name, done) = (None::<&IShellItem>, PCWSTR::null(), HRESULT(0));

    // Act
    // SAFETY: the listener looks at none of the items and texts, which may be missing.
    let answers = unsafe {
        [
            listener.StartOperations(),
            listener.PreRenameItem(0, item, name),
            listener.PostRenameItem(0, item, name, done, item),
            listener.PreMoveItem(0, item, item, name),
            listener.PostMoveItem(0, item, item, name, done, item),
            listener.PreCopyItem(0, item, item, name),
            listener.PostCopyItem(0, item, item, name, done, item),
            listener.PreNewItem(0, item, name),
            listener.PostNewItem(0, item, name, name, 0, done, item),
            listener.UpdateProgress(2, 1),
            listener.ResetTimer(),
            listener.PauseTimer(),
            listener.ResumeTimer(),
            listener.FinishOperations(done),
        ]
    };

    // Assert
    assert!(answers.iter().all(Result::is_ok), "{answers:?}");
    let report = report.lock();
    assert_eq!((report.has_bin, report.place.as_ref()), (None, None));
}
