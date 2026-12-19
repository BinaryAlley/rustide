//! Unit tests for [`NativeWindow`], with windows that are never shown.
#![expect(unsafe_code, reason = "creating a window to move is a call into user32, which Rust can only make as unsafe code")]

use std::{num::NonZeroIsize, ptr};

use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use windows_sys::{
    Win32::{
        Foundation::{HWND, RECT},
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_STYLE, WS_CAPTION, WS_POPUP, WS_THICKFRAME},
    },
    w,
};

use crate::NativeWindow;

/// A window of Windows that is never shown, which goes when it is dropped.
struct HiddenWindow(HWND);

impl HiddenWindow {
    /// Creates a window with the frame of `style` at `bounds`.
    fn new(style: WINDOW_STYLE, bounds: RECT) -> Self {
        let (width, height) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
        // SAFETY: the class exists in every process, the texts are static, and no pointer is kept.
        let window = unsafe {
            let (none, no_data) = (ptr::null_mut(), ptr::null());
            CreateWindowExW(0, w!("STATIC"), w!("hidden"), style, bounds.left, bounds.top, width, height, none, none, none, no_data)
        };
        Self(window)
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

/// Returns the middle of `rectangle`, along both axes.
const fn middle_of(rectangle: RECT) -> (i32, i32) {
    (i32::midpoint(rectangle.left, rectangle.right), i32::midpoint(rectangle.top, rectangle.bottom))
}

/// Covers QUESTION-031 and QUESTION-032: whatever frame Windows draws around a dialog, its content has the size asked for, and stands in the middle.
#[test]
fn center_content_over_when_called_should_give_the_content_its_size_in_the_middle_of_the_other_window() {
    let asking = HiddenWindow::new(WS_POPUP, RECT { left: 100, top: 120, right: 900, bottom: 720 });
    let over = NativeWindow::of(&asking).expect("the window is one of Windows");
    for style in [WS_POPUP, WS_POPUP | WS_CAPTION, WS_POPUP | WS_CAPTION | WS_THICKFRAME] {
        // Arrange
        let dialog = HiddenWindow::new(style, RECT { left: 0, top: 0, right: 300, bottom: 300 });
        let window = NativeWindow::of(&dialog).expect("the window is one of Windows");

        // Act
        let result = window.center_content_over(over, 336, 292);

        // Assert
        assert!(result.is_ok(), "style {style:#x}: {result:?}");
        let (_, content) = window.rectangles().expect("the window exists");
        assert_eq!((content.right - content.left, content.bottom - content.top), (336, 292), "style {style:#x}");
        assert_eq!(middle_of(content), (500, 420), "style {style:#x}");
    }
}

#[test]
fn center_content_over_when_a_window_is_gone_should_fail() {
    // Arrange
    let bounds = RECT { left: 0, top: 0, right: 300, bottom: 300 };
    let (open, closed) = (HiddenWindow::new(WS_POPUP, bounds), HiddenWindow::new(WS_POPUP, bounds));
    let windows = [&open, &closed].map(NativeWindow::of);
    let [Some(open_window), Some(closed_window)] = windows else { panic!("the windows are ones of Windows: {windows:?}") };
    drop(closed);

    // Act
    let results = [open_window.center_content_over(closed_window, 100, 100), closed_window.center_content_over(open_window, 100, 100)];

    // Assert
    assert!(results.iter().all(Result::is_err), "{results:?}");
}
