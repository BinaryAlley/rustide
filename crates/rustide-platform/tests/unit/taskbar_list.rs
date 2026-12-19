//! Unit tests for [`show_progress`] on the threads it is called on, with a window that is never shown.
#![expect(unsafe_code, reason = "creating a window and choosing how a thread uses components are calls into Windows, which Rust can only make as unsafe code")]

use std::{io, ptr, thread};

use windows::Win32::System::Com::{COINIT, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::{
    Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, FindWindowW, WS_POPUP},
    w,
};

use crate::{TaskbarProgress, taskbar_list::show_progress};

/// Shows a share on the button of the window with the number `window`, from a new thread that uses components as `choice` says already.
fn show_on_another_thread(window: usize, choice: Option<COINIT>) -> io::Result<()> {
    let showing = thread::spawn(move || {
        if let Some(way) = choice {
            // SAFETY: the call takes no data, and is undone below.
            unsafe {
                CoInitializeEx(None, way).ok()?;
            }
        }
        let progress = TaskbarProgress::Share { completed: 1, total: 3, has_failed: false };
        let result = show_progress(ptr::with_exposed_provenance_mut(window), Some(progress));
        if choice.is_some() {
            // SAFETY: the call above succeeded on this thread.
            unsafe {
                CoUninitialize();
            }
        }
        result
    });
    showing.join().unwrap_or_else(|_| Err(io::Error::other("the thread panicked")))
}

/// The application asks on a thread of its own, never on that of the window (AGENTS.md rule 24), and which one that is, and what ran there before, is open.
#[test]
fn show_progress_when_called_on_another_thread_than_that_of_the_window_should_be_taken_however_that_one_is_set_up() {
    // Arrange
    let (none, no_data) = (ptr::null_mut(), ptr::null());
    // SAFETY: the class exists in every process, the texts are static, and no pointer is kept.
    let window = unsafe { CreateWindowExW(0, w!("STATIC"), w!("hidden"), WS_POPUP, 0, 0, 100, 100, none, none, none, no_data) };
    // SAFETY: the name is static, and the call only looks for a window.
    let has_taskbar = !unsafe { FindWindowW(w!("Shell_TrayWnd"), ptr::null()) }.is_null();

    for choice in [None, Some(COINIT_APARTMENTTHREADED), Some(COINIT_MULTITHREADED)] {
        // Act
        let result = show_on_another_thread(window.expose_provenance(), choice);

        // Assert
        assert!(result.is_ok() || !has_taskbar, "{choice:?}: {result:?}");
    }
    // SAFETY: this thread created the window.
    unsafe {
        DestroyWindow(window);
    }
}
