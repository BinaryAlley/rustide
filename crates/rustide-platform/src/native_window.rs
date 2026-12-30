//! The [`NativeWindow`] type.

use std::io;
#[cfg(windows)]
use std::ptr;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
#[cfg(windows)]
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect},
        },
        UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
        UI::WindowsAndMessaging::{
            EnumWindows, GWL_STYLE, GetWindowInfo, GetWindowPlacement, SET_WINDOW_POS_FLAGS, SW_HIDE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            SWP_NOZORDER, SWP_SHOWWINDOW, SetWindowLongW, SetWindowPlacement, SetWindowPos, WINDOW_EX_STYLE, WINDOW_STYLE, WINDOWINFO, WINDOWPLACEMENT,
            WS_CAPTION, WS_EX_LAYERED, WS_EX_TRANSPARENT, WS_MAXIMIZE, WS_MINIMIZE, WS_POPUP, WS_THICKFRAME, WS_VISIBLE,
        },
    },
    core::BOOL,
};

#[cfg(windows)]
use crate::taskbar_list::show_progress;
use crate::{NarrowTopBorder, TaskbarButtonWatch, TaskbarProgress, WindowMove, WindowMoveWatch};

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
    // `offset` is how far to the right and down of that middle the content goes.
    pub fn center_content_over(self, over: Self, offset: (i32, i32), width: i32, height: i32) -> io::Result<()> {
        let (asking, _) = over.rectangles()?;
        let left = (i32::midpoint(asking.left, asking.right) - width / 2).saturating_add(offset.0);
        let top = (i32::midpoint(asking.top, asking.bottom) - height / 2).saturating_add(offset.1);
        self.move_content(left, top, width, height)
    }

    /// Does nothing: this system has no native window to move.
    ///
    /// # Errors
    ///
    /// Never fails.
    #[cfg(not(windows))]
    pub const fn center_content_over(self, _over: Self, _offset: (i32, i32), _width: i32, _height: i32) -> io::Result<()> {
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

    /// Calls `callback` with each step while the user moves the window by its title bar, until what this returns is dropped. It is called in the middle of
    /// handling a message, so it must not use what may be borrowed then.
    ///
    /// # Errors
    ///
    /// Returns an error when the window is gone or belongs to another thread.
    #[cfg(windows)]
    pub fn on_moved_by_user(self, callback: impl Fn(WindowMove) + 'static) -> io::Result<WindowMoveWatch> {
        WindowMoveWatch::start(self.pointer(), callback)
    }

    /// Hears nothing: Rustide does not know on this system where its windows are moved.
    ///
    /// # Errors
    ///
    /// Always returns an error of the kind [`io::ErrorKind::Unsupported`].
    #[cfg(not(windows))]
    #[expect(clippy::unused_self, reason = "the function has the same form on every system, and only Windows has something to call")]
    pub fn on_moved_by_user(self, _callback: impl Fn(WindowMove) + 'static) -> io::Result<WindowMoveWatch> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Lets the user resize the window at the top only within `height` logical pixels of its edge, until what this returns is dropped, so that the title bar
    /// below that moves it.
    ///
    /// # Errors
    ///
    /// Returns an error when the window is gone or belongs to another thread.
    #[cfg(windows)]
    pub fn narrow_top_border(self, height: f32) -> io::Result<NarrowTopBorder> {
        NarrowTopBorder::start(self.pointer(), height)
    }

    /// Changes nothing: this system has no such border over the title bar.
    ///
    /// # Errors
    ///
    /// Always returns an error of the kind [`io::ErrorKind::Unsupported`].
    #[cfg(not(windows))]
    #[expect(clippy::unused_self, reason = "the function has the same form on every system, and only Windows has something to call")]
    pub fn narrow_top_border(self, _height: f32) -> io::Result<NarrowTopBorder> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Returns whether this window is the first one at `x`, `y`, in physical pixels of the screen, leaving out `besides` and the windows that nobody can point
    /// at: those that are hidden, minimized or on another desktop, and those that let the pointer through.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the window is gone.
    #[cfg(windows)]
    pub fn is_topmost_at(self, x: i32, y: i32, besides: &[Self]) -> io::Result<bool> {
        self.information()?;
        let first = Self::all_from_the_front()?.into_iter().find(|window| !besides.contains(window) && window.can_be_pointed_at(x, y));
        Ok(first == Some(self))
    }

    /// Finds nothing out: Rustide does not know on this system where windows are.
    ///
    /// # Errors
    ///
    /// Always returns an error of the kind [`io::ErrorKind::Unsupported`].
    #[cfg(not(windows))]
    #[expect(clippy::unused_self, reason = "the function has the same form on every system, and only Windows has something to call")]
    pub fn is_topmost_at(self, _x: i32, _y: i32, _besides: &[Self]) -> io::Result<bool> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Returns where the top left corner of the window's content is, in physical pixels of the screen.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the window is gone.
    #[cfg(windows)]
    pub fn content_origin(self) -> io::Result<(i32, i32)> {
        let (_, content) = self.rectangles()?;
        Ok((content.left, content.top))
    }

    /// Finds nothing out: Rustide does not know on this system where windows are.
    ///
    /// # Errors
    ///
    /// Always returns an error of the kind [`io::ErrorKind::Unsupported`].
    #[cfg(not(windows))]
    #[expect(clippy::unused_self, reason = "the function has the same form on every system, and only Windows has something to call")]
    pub fn content_origin(self) -> io::Result<(i32, i32)> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Returns whether the window is minimized. A window that is gone is not.
    #[cfg(windows)]
    pub fn is_minimized(self) -> bool {
        self.information().is_ok_and(|information| information.dwStyle & WS_MINIMIZE != 0)
    }

    /// Returns that the window is not minimized: this system has no native window.
    #[cfg(not(windows))]
    #[expect(clippy::unused_self, reason = "the function has the same form on every system, and only Windows has something to call")]
    pub const fn is_minimized(self) -> bool {
        false
    }

    /// Moves and sizes the window so that its content is at `x`, `y` and `width` by `height` large, in physical pixels of the screen. It is neither shown nor
    /// activated by that.
    ///
    /// The window is told at once that it has changed, so this must be called while nothing that handles that is borrowed.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the window is gone or cannot be moved.
    #[cfg(windows)]
    pub fn place_content(self, x: i32, y: i32, width: i32, height: i32) -> io::Result<()> {
        self.move_content(x, y, width, height)?;
        let (_, content) = self.rectangles()?;
        if (content.left, content.top, content.right - content.left, content.bottom - content.top) == (x, y, width, height) {
            return Ok(());
        }
        // The window came to a monitor with another scaling and took the size and the frame that go with that.
        self.move_content(x, y, width, height)
    }

    /// Says where the content of the window, which is maximized, is once it no longer is: at `x`, `y` and `width` by `height` large, in physical pixels of the
    /// screen. The window stays maximized, and hidden if it is.
    ///
    /// The window is told at once that it has changed, so this must be called while nothing that handles that is borrowed.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the window is gone or its place cannot be changed.
    #[cfg(windows)]
    pub fn place_restored_content(self, x: i32, y: i32, width: i32, height: i32) -> io::Result<()> {
        let information = self.information()?;
        let content = RECT { left: x, top: y, right: x + width, bottom: y + height };
        #[expect(unsafe_code, reason = "asking how a window is scaled is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: the call takes a number only and returns zero for a handle that is no window any more.
        let dpi = unsafe { GetDpiForWindow(self.pointer()) };
        let around = window_frame(content, information.dwStyle & !WS_MAXIMIZE, information.dwExStyle, dpi)?;
        let (left, top) = taskbar_offset(around)?;
        let mut placement = WINDOWPLACEMENT { length: u32::try_from(size_of::<WINDOWPLACEMENT>()).map_err(io::Error::other)?, ..WINDOWPLACEMENT::default() };
        #[expect(unsafe_code, reason = "asking where a window is is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: `placement` lives until the call returns and says how large it is; a handle that is no window any more makes the call fail.
        let is_known = unsafe { GetWindowPlacement(self.pointer(), &raw mut placement) };
        if is_known == 0 {
            return Err(io::Error::last_os_error());
        }
        placement.rcNormalPosition = RECT { left: around.left - left, top: around.top - top, right: around.right - left, bottom: around.bottom - top };
        if information.dwStyle & WS_VISIBLE == 0 {
            placement.showCmd = SW_HIDE.cast_unsigned();
        }
        #[expect(unsafe_code, reason = "changing where a window is is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: `placement` lives until the call returns and says how large it is; a handle that is no window any more makes the call fail.
        let is_changed = unsafe { SetWindowPlacement(self.pointer(), &raw const placement) };
        if is_changed == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }

    /// Changes nothing: Rustide does not know on this system where windows are.
    ///
    /// # Errors
    ///
    /// Always returns an error of the kind [`io::ErrorKind::Unsupported`].
    #[cfg(not(windows))]
    #[expect(clippy::unused_self, reason = "the function has the same form on every system, and only Windows has something to call")]
    pub fn place_restored_content(self, _x: i32, _y: i32, _width: i32, _height: i32) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Moves nothing: Rustide does not know on this system where windows are.
    ///
    /// # Errors
    ///
    /// Always returns an error of the kind [`io::ErrorKind::Unsupported`].
    #[cfg(not(windows))]
    #[expect(clippy::unused_self, reason = "the function has the same form on every system, and only Windows has something to call")]
    pub fn place_content(self, _x: i32, _y: i32, _width: i32, _height: i32) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Takes away everything that the system draws around the content, such as a border, a title bar and a shadow. The content grows by that. The window is
    /// neither shown nor activated.
    ///
    /// The window is told at once that it has changed, so this must be called while nothing that handles that is borrowed.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the window is gone or keeps its frame.
    #[cfg(windows)]
    pub fn remove_frame(self) -> io::Result<()> {
        let style = self.information()?.dwStyle & !(WS_CAPTION | WS_THICKFRAME) | WS_POPUP;
        #[expect(unsafe_code, reason = "changing how a window looks is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: the call takes numbers only and fails for a handle that is no window any more. The style has no meaning for the memory of the window.
        unsafe {
            SetWindowLongW(self.pointer(), GWL_STYLE, style.cast_signed());
        }
        self.update_with(SWP_FRAMECHANGED)?;
        if self.information()?.dwStyle & WS_CAPTION == 0 { Ok(()) } else { Err(io::Error::other("the window has kept its frame")) }
    }

    /// Changes nothing: this system has no native window.
    ///
    /// # Errors
    ///
    /// Always returns an error of the kind [`io::ErrorKind::Unsupported`].
    #[cfg(not(windows))]
    #[expect(clippy::unused_self, reason = "the function has the same form on every system, and only Windows has something to call")]
    pub fn remove_frame(self) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Shows the window without activating it, so that the keys stay where they are.
    ///
    /// The window is told at once that it has changed, so this must be called while nothing that handles that is borrowed.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the window is gone.
    #[cfg(windows)]
    pub fn show_inactive(self) -> io::Result<()> {
        self.update_with(SWP_SHOWWINDOW)
    }

    /// Shows nothing: this system has no native window.
    ///
    /// # Errors
    ///
    /// Always returns an error of the kind [`io::ErrorKind::Unsupported`].
    #[cfg(not(windows))]
    #[expect(clippy::unused_self, reason = "the function has the same form on every system, and only Windows has something to call")]
    pub fn show_inactive(self) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Changes what `flags` say about the window, which neither moves nor becomes active by that.
    #[cfg(windows)]
    fn update_with(self, flags: SET_WINDOW_POS_FLAGS) -> io::Result<()> {
        let kept = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        #[expect(unsafe_code, reason = "changing a window is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: SetWindowPos takes numbers only and fails for a handle that is no window any more.
        let is_changed = unsafe { SetWindowPos(self.pointer(), ptr::null_mut(), 0, 0, 0, 0, kept | flags) };
        if is_changed == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }

    /// Moves and sizes the window so that its content is at `x`, `y` and `width` by `height` large, with the frame that it has now outside of that.
    #[cfg(windows)]
    fn move_content(self, x: i32, y: i32, width: i32, height: i32) -> io::Result<()> {
        let (around, content) = self.rectangles()?;
        let (left, top) = (content.left - around.left, content.top - around.top);
        let (right, bottom) = (around.right - content.right, around.bottom - content.bottom);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        #[expect(unsafe_code, reason = "moving a window is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: SetWindowPos takes numbers only and fails for a handle that is no window any more.
        let is_moved = unsafe { SetWindowPos(self.pointer(), ptr::null_mut(), x - left, y - top, width + left + right, height + top + bottom, flags) };
        if is_moved == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }

    /// Returns every window of the desktop that is in no other one, from the one in front to the last.
    #[cfg(windows)]
    fn all_from_the_front() -> io::Result<Vec<Self>> {
        let mut found: Vec<Self> = Vec::new();
        #[expect(unsafe_code, reason = "going through the windows is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: `note_window` has the signature that Windows calls, and only until this call returns, as long as `found` lives and nothing else uses it.
        let is_complete = unsafe { EnumWindows(Some(note_window), (&raw mut found).expose_provenance().cast_signed()) };
        if is_complete == 0 { Err(io::Error::last_os_error()) } else { Ok(found) }
    }

    /// Returns whether the window is at `x`, `y` and would be the one that a click there goes to, if no other were in front of it.
    #[cfg(windows)]
    fn can_be_pointed_at(self, x: i32, y: i32) -> bool {
        // A window that closes meanwhile is nowhere.
        let Ok(information) = self.information() else { return false };
        let is_seen = information.dwStyle & (WS_VISIBLE | WS_MINIMIZE) == WS_VISIBLE;
        let lets_through = information.dwExStyle & (WS_EX_LAYERED | WS_EX_TRANSPARENT) == WS_EX_LAYERED | WS_EX_TRANSPARENT;
        if !is_seen || lets_through || !contains(information.rcWindow, x, y) || self.is_on_another_desktop() {
            return false;
        }
        // Around a window that can be sized is a border that is there for the mouse and that nobody sees.
        information.dwStyle & WS_THICKFRAME == 0 || self.seen_rectangle().is_none_or(|seen| contains(seen, x, y))
    }

    /// Returns whether the system keeps the window from being seen although it counts as shown, as it does with the windows of the other virtual desktops.
    #[cfg(windows)]
    fn is_on_another_desktop(self) -> bool {
        let mut reason = 0_u32;
        #[expect(unsafe_code, reason = "asking how a window is drawn is a call into dwmapi, which Rust can only make as unsafe code")]
        // SAFETY: this attribute is a number of 4 bytes, for which `reason` has the room until the call returns. The call fails for a handle that is no window.
        let result = unsafe { DwmGetWindowAttribute(self.pointer(), DWMWA_CLOAKED.cast_unsigned(), (&raw mut reason).cast(), 4) };
        result >= 0 && reason != 0
    }

    /// Returns where the part of the window is that people see, without the invisible border around it.
    #[cfg(windows)]
    fn seen_rectangle(self) -> Option<RECT> {
        let mut seen = RECT::default();
        let attribute = DWMWA_EXTENDED_FRAME_BOUNDS.cast_unsigned();
        #[expect(unsafe_code, reason = "asking how a window is drawn is a call into dwmapi, which Rust can only make as unsafe code")]
        // SAFETY: this attribute is a rectangle of 16 bytes, for which `seen` has the room until the call returns. The call fails for a handle that is no
        // window.
        let result = unsafe { DwmGetWindowAttribute(self.pointer(), attribute, (&raw mut seen).cast(), 16) };
        (result >= 0).then_some(seen)
    }

    /// Returns where the whole window and its content are on the screen.
    #[cfg(windows)]
    fn rectangles(self) -> io::Result<(RECT, RECT)> {
        let information = self.information()?;
        Ok((information.rcWindow, information.rcClient))
    }

    /// Returns where the window is on the screen, and its styles.
    #[cfg(windows)]
    fn information(self) -> io::Result<WINDOWINFO> {
        let size = u32::try_from(size_of::<WINDOWINFO>()).map_err(io::Error::other)?;
        let mut information = WINDOWINFO { cbSize: size, ..WINDOWINFO::default() };
        #[expect(unsafe_code, reason = "asking where a window is is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: `information` lives until the call returns and says how large it is; a handle that is no window any more makes the call fail.
        let is_known = unsafe { GetWindowInfo(self.pointer(), &raw mut information) };
        if is_known == 0 { Err(io::Error::last_os_error()) } else { Ok(information) }
    }

    /// Returns the handle as the functions of Windows take it.
    #[cfg(windows)]
    const fn pointer(self) -> HWND {
        ptr::with_exposed_provenance_mut(self.handle.cast_unsigned())
    }
}

/// Windows calls this with each `window` of the desktop and the address of a vector, to which the window is added. Returns that it wants the next one, too.
#[cfg(windows)]
#[expect(unsafe_code, reason = "Windows calls this function with the address of the vector, which Rust can only follow in unsafe code")]
unsafe extern "system" fn note_window(window: HWND, address: LPARAM) -> BOOL {
    // SAFETY: the address is that of the vector in `NativeWindow::all_from_the_front`, which waits for this and does not use the vector meanwhile.
    let found = unsafe { &mut *ptr::with_exposed_provenance_mut::<Vec<NativeWindow>>(address.cast_unsigned()) };
    found.push(NativeWindow { handle: window.expose_provenance().cast_signed() });
    1
}

/// Returns where a window is whose content is at `content` when it has the frame of `style` and `extended_style` and is drawn with `dpi` pixels per inch.
///
/// # Errors
///
/// Returns the operating system's error when it knows no such frame.
#[cfg(windows)]
pub(crate) fn window_frame(content: RECT, style: WINDOW_STYLE, extended_style: WINDOW_EX_STYLE, dpi: u32) -> io::Result<RECT> {
    let mut around = content;
    #[expect(unsafe_code, reason = "asking how large a frame is is a call into user32, which Rust can only make as unsafe code")]
    // SAFETY: the rectangle lives until the call returns, and everything else is a number.
    let is_known = unsafe { AdjustWindowRectExForDpi(&raw mut around, style, 0, extended_style, dpi) };
    if is_known == 0 { Err(io::Error::last_os_error()) } else { Ok(around) }
}

/// Returns how far a taskbar at the left or at the top moves the point from which the system counts the place of a window that is maximized, on the monitor
/// that `window` is nearest to.
#[cfg(windows)]
fn taskbar_offset(window: RECT) -> io::Result<(i32, i32)> {
    #[expect(unsafe_code, reason = "asking for a monitor is a call into user32, which Rust can only make as unsafe code")]
    // SAFETY: the rectangle lives until the call returns.
    let monitor = unsafe { MonitorFromRect(&raw const window, MONITOR_DEFAULTTONEAREST) };
    let mut information = MONITORINFO { cbSize: u32::try_from(size_of::<MONITORINFO>()).map_err(io::Error::other)?, ..MONITORINFO::default() };
    #[expect(unsafe_code, reason = "asking about a monitor is a call into user32, which Rust can only make as unsafe code")]
    // SAFETY: `information` lives until the call returns and says how large it is; a handle that is no monitor any more makes the call fail.
    let is_known = unsafe { GetMonitorInfoW(monitor, &raw mut information) };
    if is_known == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((information.rcWork.left - information.rcMonitor.left, information.rcWork.top - information.rcMonitor.top))
}

/// Returns whether `x`, `y` is in `rectangle`.
#[cfg(windows)]
fn contains(rectangle: RECT, x: i32, y: i32) -> bool {
    (rectangle.left..rectangle.right).contains(&x) && (rectangle.top..rectangle.bottom).contains(&y)
}

#[cfg(all(test, windows))]
#[path = "../tests/unit/native_window.rs"]
mod tests;
