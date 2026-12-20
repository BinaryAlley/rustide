//! The recycle bin of Windows.
//!
//! The shell moves items there. When it cannot keep one, because that is too large or a path in it too long, it deletes the item for good without a word, or it
//! asks in a window of its own when it is told to warn. It offers no way to learn this before. So it is told to warn, and does its work on a desktop that
//! nobody sees, where every window that it opens is closed at once. That is the answer "no", and the item stays where it is (FILEOP-053).

use std::{
    io,
    mem::ManuallyDrop,
    os::windows::ffi::OsStrExt as _,
    path::{Path, PathBuf, absolute},
    sync::{
        Arc,
        mpsc::{RecvTimeoutError, channel},
    },
    thread,
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use windows::{
    Win32::{
        System::Com::{CLSCTX_ALL, CoCreateInstance},
        UI::Shell::{
            FILEOPERATION_FLAGS, FOF_ALLOWUNDO, FOF_NO_UI, FOF_WANTNUKEWARNING, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FileOperation, IFileOperation,
            IFileOperationProgressSink, IShellItem, SHCreateItemFromParsingName,
        },
    },
    core::PCWSTR,
};

use crate::{
    RecycleBinError,
    component_use::ComponentUse,
    recycle_bin::windows::{
        deletion_listener::{DeletionListener, ShellReport},
        unseen_desktop::UnseenDesktop,
    },
};

mod deletion_listener;
mod unseen_desktop;

/// How long to wait before looking again whether a window has opened.
const WINDOW_PAUSE: Duration = Duration::from_millis(15);

/// How long the shell can take. It only gives the item another place on the same drive, so longer than this means that it waits for something.
const PATIENCE: Duration = Duration::from_mins(1);

/// How the shell is to delete: into the recycle bin, at once and without showing anything, except a warning before it would delete something for good.
const FLAGS: FILEOPERATION_FLAGS = FILEOPERATION_FLAGS(FOF_NO_UI.0 | FOF_ALLOWUNDO.0 | FOFX_RECYCLEONDELETE.0 | FOFX_EARLYFAILURE.0 | FOF_WANTNUKEWARNING.0);

/// Returns whether there is a recycle bin for `item`.
///
/// # Errors
///
/// Returns the error of Windows when nobody can tell.
pub(super) fn serves(item: &Path) -> io::Result<bool> {
    let outcome = run_shell(item, true)?;
    match (outcome.report.has_bin, outcome.result) {
        (Some(has_bin), _) => Ok(has_bin),
        (None, Err(error)) => Err(error),
        (None, Ok(())) => Err(io::Error::other("Windows did not say whether there is a recycle bin")),
    }
}

/// Puts `item` into the recycle bin and returns where it lies there.
///
/// # Errors
///
/// Returns why that was not possible. Then the item is where it was.
pub(super) fn take(item: &Path) -> Result<PathBuf, RecycleBinError> {
    let outcome = run_shell(item, false)?;
    match (outcome.report, outcome.result) {
        (ShellReport { place: Some(place), .. }, _) => Ok(place),
        (ShellReport { has_bin: Some(false), .. }, _) => Err(RecycleBinError::Missing),
        _ if outcome.has_warned => Err(RecycleBinError::TooLarge),
        (_, Err(error)) => Err(error.into()),
        (_, Ok(())) => Err(io::Error::other("Windows did not say where the item is now").into()),
    }
}

/// What came out of one call of the shell.
struct ShellOutcome {
    /// What it said on the way.
    report: ShellReport,
    /// Whether it opened a window to warn, which was answered with no.
    has_warned: bool,
    /// How it ended.
    result: io::Result<()>,
}

/// Lets the shell put `item` into the recycle bin, or only look at it with `is_question`, and closes every window that it opens.
///
/// The unseen desktop and the warning are needed, although the listener hears of each item before it is deleted: the flags that it gets say only whether the
/// drive has a recycle bin, and they are the same for an item that is too large or has paths that are too long. Without the warning Windows deletes such an
/// item for good and calls that a success (measured with Windows 10 on 2026-12-20).
///
/// # Errors
///
/// Returns why the shell could not be called.
fn run_shell(item: &Path, is_question: bool) -> io::Result<ShellOutcome> {
    let path = absolute(item)?;
    let report = Arc::new(Mutex::new(ShellReport::default()));
    let desktop = UnseenDesktop::create()?;
    let (sender, receiver) = channel();
    let (number, shared_report) = (desktop.number(), Arc::clone(&report));
    // A thread can only go to another desktop before it has a window, so it has to be a new one.
    let worker = thread::Builder::new().name("recycle bin".to_owned()).spawn(move || {
        let result = delete(&path, number, shared_report, is_question);
        // Nobody listens any more only when the other thread is gone.
        sender.send(result).unwrap_or_else(|error| tracing::debug!(%error, "nobody waits for the recycle bin"));
    })?;
    let start = Instant::now();
    let mut has_warned = false;
    let result = loop {
        match receiver.recv_timeout(WINDOW_PAUSE) {
            Ok(result) => break result,
            Err(RecvTimeoutError::Timeout) if start.elapsed() < PATIENCE => has_warned |= desktop.close_windows(),
            Err(RecvTimeoutError::Timeout) => {
                report.lock().is_given_up = true;
                // The thread still needs the desktop, so both stay until Rustide ends.
                let _kept = ManuallyDrop::new(desktop);
                return Err(io::Error::new(io::ErrorKind::TimedOut, "Windows does not finish moving it"));
            }
            Err(RecvTimeoutError::Disconnected) => break Err(io::Error::other("the thread for the recycle bin ended early")),
        }
    };
    if worker.join().is_err() {
        tracing::warn!("the thread for the recycle bin failed");
    }
    let report = report.lock().clone();
    Ok(ShellOutcome { report, has_warned, result })
}

/// Takes this thread, which has no window yet, to the desktop with the handle `desktop`, and deletes the item at `path` with the shell there.
///
/// # Errors
///
/// Returns the error of Windows, also when the shell was stopped.
#[expect(unsafe_code, reason = "the shell is a component of Windows, which Rust can only call as unsafe code")]
fn delete(path: &Path, desktop: usize, report: Arc<Mutex<ShellReport>>, is_question: bool) -> io::Result<()> {
    UnseenDesktop::enter(desktop)?;
    let _component_use = ComponentUse::start()?;
    let text: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: this thread may use components until `_component_use` is dropped, which is after everything below.
    let operation: IFileOperation = unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_ALL)? };
    // SAFETY: the text ends with zero and lives until the call returns.
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(PCWSTR(text.as_ptr()), None)? };
    let listener: IFileOperationProgressSink = DeletionListener::new(report, is_question).into();
    // SAFETY: the call takes a number only.
    unsafe {
        operation.SetOperationFlags(FLAGS)?;
    }
    // SAFETY: both are components of this thread, and the operation keeps them as long as it needs them.
    unsafe {
        operation.DeleteItem(&item, &listener)?;
    }
    // SAFETY: the call takes no data.
    unsafe {
        operation.PerformOperations()?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/recycle_bin/windows.rs"]
mod tests;
