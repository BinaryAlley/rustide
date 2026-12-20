//! The [`UnseenDesktop`] type.

use std::{
    io, process, ptr,
    sync::atomic::{AtomicU64, Ordering},
};

use windows::{
    Win32::{
        Foundation::{GENERIC_ALL, HWND, LPARAM, WPARAM},
        System::StationsAndDesktops::{CloseDesktop, CreateDesktopW, DESKTOP_CONTROL_FLAGS, EnumDesktopWindows, HDESK, SetThreadDesktop},
        UI::WindowsAndMessaging::{IsWindowVisible, PostMessageW, WM_CLOSE},
    },
    core::{BOOL, HSTRING},
};

/// How many were created, which tells their names apart.
static CREATED: AtomicU64 = AtomicU64::new(0);

/// A desktop that is never shown. What opens there takes the focus from nobody.
pub(super) struct UnseenDesktop(HDESK);

impl UnseenDesktop {
    /// Creates one that nobody else has, so that only windows of its own use open there.
    ///
    /// # Errors
    ///
    /// Returns the error of Windows when there can be no more desktops.
    #[expect(unsafe_code, reason = "desktops are made by a call into user32, which Rust can only make as unsafe code")]
    pub(super) fn create() -> io::Result<Self> {
        let name = HSTRING::from(format!("rustide-recycle-bin-{}-{}", process::id(), CREATED.fetch_add(1, Ordering::Relaxed)));
        // SAFETY: the name lives until the call returns, and the other pointers may be missing.
        let desktop = unsafe { CreateDesktopW(&name, None, None, DESKTOP_CONTROL_FLAGS(0), GENERIC_ALL.0, None)? };
        Ok(Self(desktop))
    }

    /// Returns the number of the handle, which other threads of this process can use too.
    pub(super) fn number(&self) -> usize {
        self.0.0.expose_provenance()
    }

    /// Takes this thread, which must not have a window yet, to the desktop with the handle `number`.
    ///
    /// # Errors
    ///
    /// Returns the error of Windows when the desktop is closed or the thread has a window.
    #[expect(unsafe_code, reason = "a thread changes its desktop by a call into user32, which Rust can only make as unsafe code")]
    pub(super) fn enter(number: usize) -> io::Result<()> {
        // SAFETY: the call fails for a handle that is no desktop of this process.
        unsafe {
            SetThreadDesktop(HDESK(ptr::with_exposed_provenance_mut(number)))?;
        }
        Ok(())
    }

    /// Closes every window that can be seen on the desktop, and returns whether there was one.
    #[expect(unsafe_code, reason = "windows are found by a call into user32, which Rust can only make as unsafe code")]
    pub(super) fn close_windows(&self) -> bool {
        let mut has_closed = false;
        // SAFETY: the desktop is open as long as this lives, and `close_window` uses the flag only before the call returns. It fails when there is no window.
        let _result = unsafe { EnumDesktopWindows(Some(self.0), Some(close_window), LPARAM((&raw mut has_closed).expose_provenance().cast_signed())) };
        has_closed
    }
}

impl Drop for UnseenDesktop {
    fn drop(&mut self) {
        #[expect(unsafe_code, reason = "a desktop is given back by a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: the handle comes from `create`, and the thread that was on the desktop has ended.
        let closed = unsafe { CloseDesktop(self.0) };
        if let Err(error) = closed {
            tracing::debug!(%error, "a desktop that nobody sees stays until Rustide ends");
        }
    }
}

/// Closes `window` if it can be seen, and notes that in the flag at `has_closed`. The result says to go on with the next window.
#[expect(unsafe_code, reason = "this is called by user32 with the address of the flag, and calls into it")]
unsafe extern "system" fn close_window(window: HWND, has_closed: LPARAM) -> BOOL {
    // SAFETY: the call fails for a handle that is no window any more.
    let is_visible = unsafe { IsWindowVisible(window) };
    if is_visible.as_bool() {
        // SAFETY: as before. The message has no data.
        let posted = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        if let Err(error) = posted {
            tracing::warn!(%error, "a question of Windows about the recycle bin could not be closed");
        }
        let flag: *mut bool = ptr::with_exposed_provenance_mut(has_closed.0.cast_unsigned());
        // SAFETY: `close_windows` gives the address of its flag, which lives until the enumeration has ended, and nobody else uses it meanwhile.
        unsafe {
            flag.write(true);
        }
    }
    true.into()
}

#[cfg(test)]
#[path = "../../../tests/unit/recycle_bin/windows/unseen_desktop.rs"]
mod tests;
