//! The [`NativeWindow`] type.

use std::io;
#[cfg(windows)]
use std::ptr;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::{GetWindowInfo, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, WINDOWINFO},
};

#[cfg(windows)]
use crate::taskbar_list::show_progress;
use crate::{TaskbarButtonWatch, TaskbarProgress};

/// A window as the operating system knows it, for what the user interface toolkit has no function for.
///
/// It is only the window's number: it keeps the window neither open nor alive, and every function fails once the window is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeWindow {
    /// The window's handle on Windows.
    handle: isize,
}

impl NativeWindow {
    /// Returns what `window` is on Windows; `None` on other systems, and for a window that exists only in a test.
    pub fn of(window: &impl HasWindowHandle) -> Option<Self> {
        let RawWindowHandle::Win32(window_handle) = window.window_handle().ok()?.as_raw() else { return None };
        Some(Self { handle: window_handle.hwnd.get() })
    }

    /// Moves and sizes the window so that its content is `width` by `height` physical pixels large and its middle is the middle of `over`. What the system
    /// draws around the content, such as an invisible border, is added outside.
    ///
    /// The window is told at once that it has changed, so this must be called while nothing that handles that is borrowed. On other systems than Windows there
    /// is no native window, so nothing calls it there.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when one of the windows is gone or cannot be moved.
    #[cfg(windows)]
    pub fn center_content_over(self, over: Self, width: i32, height: i32) -> io::Result<()> {
        let (around, content) = self.rectangles()?;
        let (asking, _) = over.rectangles()?;
        let (left, top) = (content.left - around.left, content.top - around.top);
        let (right, bottom) = (around.right - content.right, around.bottom - content.bottom);
        let x = i32::midpoint(asking.left, asking.right) - width / 2 - left;
        let y = i32::midpoint(asking.top, asking.bottom) - height / 2 - top;
        #[expect(unsafe_code, reason = "moving a window is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: SetWindowPos takes numbers only and fails for a handle that is no window any more.
        let is_moved =
            unsafe { SetWindowPos(self.pointer(), ptr::null_mut(), x, y, width + left + right, height + top + bottom, SWP_NOZORDER | SWP_NOACTIVATE) };
        if is_moved == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }

    /// Does nothing: this system has no native window to move.
    ///
    /// # Errors
    ///
    /// Never fails.
    #[cfg(not(windows))]
    pub const fn center_content_over(self, _over: Self, _width: i32, _height: i32) -> io::Result<()> {
        Ok(())
    }

    /// Shows `progress` on the window's button in the taskbar, or nothing. The system forgets it when it makes the button anew
    /// ([`Self::on_taskbar_button_created`]).
    ///
    /// Another program draws the taskbar, so this can take as long as that program does, and belongs on another thread than that of the user interface.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when there is no taskbar or it refuses.
    #[cfg(windows)]
    pub fn show_taskbar_progress(self, progress: Option<TaskbarProgress>) -> io::Result<()> {
        show_progress(self.pointer(), progress)
    }

    /// Shows nothing: Rustide has no progress on the taskbar of this system yet.
    ///
    /// # Errors
    ///
    /// Always returns an error of the kind [`io::ErrorKind::Unsupported`].
    #[cfg(not(windows))]
    #[expect(clippy::unused_self, reason = "the function has the same form on every system, and only Windows has something to call")]
    pub fn show_taskbar_progress(self, _progress: Option<TaskbarProgress>) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Calls `callback` each time the system has made the window's button in the taskbar, until what this returns is dropped. It is called in the middle of
    /// handling a message, so it must not use what may be borrowed then.
    ///
    /// # Errors
    ///
    /// Returns an error when the window is gone or belongs to another thread.
    #[cfg(windows)]
    pub fn on_taskbar_button_created(self, callback: impl Fn() + 'static) -> io::Result<TaskbarButtonWatch> {
        TaskbarButtonWatch::start(self.pointer(), callback)
    }

    /// Hears nothing: this system does not say when a window has a button.
    ///
    /// # Errors
    ///
    /// Always returns an error of the kind [`io::ErrorKind::Unsupported`].
    #[cfg(not(windows))]
    #[expect(clippy::unused_self, reason = "the function has the same form on every system, and only Windows has something to call")]
    pub fn on_taskbar_button_created(self, _callback: impl Fn() + 'static) -> io::Result<TaskbarButtonWatch> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Returns where the whole window and its content are on the screen.
    #[cfg(windows)]
    fn rectangles(self) -> io::Result<(RECT, RECT)> {
        let size = u32::try_from(size_of::<WINDOWINFO>()).map_err(io::Error::other)?;
        let mut information = WINDOWINFO { cbSize: size, ..WINDOWINFO::default() };
        #[expect(unsafe_code, reason = "asking where a window is is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: `information` lives until the call returns and says how large it is; a handle that is no window any more makes the call fail.
        let is_known = unsafe { GetWindowInfo(self.pointer(), &raw mut information) };
        if is_known == 0 { Err(io::Error::last_os_error()) } else { Ok((information.rcWindow, information.rcClient)) }
    }

    /// Returns the handle as the functions of Windows take it.
    #[cfg(windows)]
    const fn pointer(self) -> HWND {
        ptr::with_exposed_provenance_mut(self.handle.cast_unsigned())
    }
}

#[cfg(all(test, windows))]
#[path = "../tests/unit/native_window.rs"]
mod tests;
