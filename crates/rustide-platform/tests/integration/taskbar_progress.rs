//! Integration tests for the progress on a taskbar button, with windows that are never shown and so have none. What the taskbar draws cannot be read, so these
//! tests show only that the calls are made as Windows takes them.
#![cfg(windows)]
#![expect(unsafe_code, reason = "creating a window and telling it something are calls into user32, which Rust can only make as unsafe code")]

use std::{cell::Cell, num::NonZeroIsize, ptr, rc::Rc};

use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use rustide_platform::{NativeWindow, TaskbarProgress};
use windows_sys::{
    Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, FindWindowW, RegisterWindowMessageW, SendMessageW, WM_NULL, WS_POPUP},
    },
    w,
};

/// A window of Windows that is never shown, which goes when it is dropped.
struct HiddenWindow(HWND);

impl HiddenWindow {
    /// Creates a window.
    fn new() -> Self {
        // SAFETY: the class exists in every process, the texts are static, and no pointer is kept.
        let window = unsafe {
            let (none, no_data) = (ptr::null_mut(), ptr::null());
            CreateWindowExW(0, w!("STATIC"), w!("hidden"), WS_POPUP, 0, 0, 100, 100, none, none, none, no_data)
        };
        Self(window)
    }

    /// Tells the window `message`, and returns once it has taken note of it.
    fn tell(&self, message: u32) {
        // SAFETY: the window belongs to this thread, and the message has no data.
        unsafe {
            SendMessageW(self.0, message, 0, 0);
        }
    }
}

impl Drop for HiddenWindow {
    fn drop(&mut self) {
        // SAFETY: this thread created the window, and a handle that is no window any more makes the call fail.
        unsafe {
            DestroyWindow(self.0);
        }
    }
}

impl HasWindowHandle for HiddenWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let number = NonZeroIsize::new(self.0.expose_provenance().cast_signed()).ok_or(HandleError::Unavailable)?;
        // SAFETY: the window lives as long as `self`.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(number))) })
    }
}

/// Returns whether this session of Windows has a taskbar, which one that nobody is logged on to has not.
fn has_taskbar() -> bool {
    // SAFETY: the name is static, and the call only looks for a window.
    !unsafe { FindWindowW(w!("Shell_TrayWnd"), ptr::null()) }.is_null()
}

/// Covers MAINWIN-049: everything that can be asked for is taken where there is a taskbar, also counts that make no share, and again and again.
#[test]
fn show_taskbar_progress_when_there_is_a_taskbar_should_be_taken() {
    // Arrange
    let share = |completed, total, has_failed| Some(TaskbarProgress::Share { completed, total, has_failed });
    let hidden = HiddenWindow::new();
    let window = NativeWindow::of(&hidden).expect("the window is one of Windows");
    let wanted = [
        Some(TaskbarProgress::WithoutShare),
        share(0, 12, false),
        share(3, 12, false),
        share(3, 12, true),
        share(12, 12, true),
        share(15, 12, false),
        share(0, 0, false),
        share(usize::MAX, usize::MAX, false),
        None,
        None,
    ];

    for progress in wanted {
        // Act
        let result = window.show_taskbar_progress(progress);

        // Assert
        assert!(result.is_ok() || !has_taskbar(), "{progress:?}: {result:?}");
    }
}

/// Covers MAINWIN-049: Windows says when a window has a button, which is also so when the taskbar was started anew. It is heard until nobody asks any more.
#[test]
fn on_taskbar_button_created_when_windows_says_so_should_call_back_each_time_until_dropped() {
    // Arrange
    // SAFETY: the name is static; the same name has the same number in every program.
    let created = unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) };
    let (hidden, other) = (HiddenWindow::new(), HiddenWindow::new());
    let window = NativeWindow::of(&hidden).expect("the window is one of Windows");
    let count = Rc::new(Cell::new(0));
    let counted = Rc::clone(&count);
    let watch = window.on_taskbar_button_created(move || counted.set(counted.get() + 1)).expect("the window can be listened to");

    // Act
    hidden.tell(WM_NULL);
    other.tell(created);
    let after_others = count.get();
    hidden.tell(created);
    hidden.tell(created);
    let after_both = count.get();
    drop(watch);
    hidden.tell(created);

    // Assert
    assert_ne!(created, 0, "Windows knows the message");
    assert_eq!((after_others, after_both, count.get()), (0, 2, 2));
}

/// Covers MAINWIN-049: the window may be gone before whoever listens to it is.
#[test]
fn on_taskbar_button_created_when_the_window_is_gone_should_let_go_without_harm() {
    // Arrange
    let hidden = HiddenWindow::new();
    let window = NativeWindow::of(&hidden).expect("the window is one of Windows");
    let called = Rc::new(Cell::new(false));
    let noted = Rc::clone(&called);
    let watch = window.on_taskbar_button_created(move || noted.set(true)).expect("the window can be listened to");

    // Act
    drop(hidden);
    let listening_again = window.on_taskbar_button_created(|| ());
    drop(watch);

    // Assert
    assert!(listening_again.is_err(), "a window that is gone cannot be listened to");
    assert!(!called.get());
    assert_eq!(Rc::strong_count(&called), 1, "what was to be called is let go");
}
