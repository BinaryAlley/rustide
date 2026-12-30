//! The [`NarrowTopBorder`] type.

#[cfg(not(windows))]
use std::convert::Infallible;
use std::fmt;
#[cfg(windows)]
use std::io;

#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    UI::{
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{GetWindowRect, HTTOP, SM_CXPADDEDBORDER, SM_CYSIZEFRAME, USER_DEFAULT_SCREEN_DPI, WM_NCDESTROY, WM_NCHITTEST},
    },
};

/// The number by which Windows tells [`answer`] from other functions of a window. There is one for each window.
#[cfg(windows)]
const NUMBER: usize = 1;

/// Keeps the upper border of a window, by which the user resizes it, as narrow as it was asked to be, so that the title bar below it moves the window
/// (DOCK-078). Dropping this gives the window its former border back.
///
/// A window without a title bar of the system says itself where it can be resized. gpui makes that as wide at the top as the system's frame is, which covers
/// nearly half of a low title bar. Where the system draws the title bar, its own border covers as much of it. On other systems than Windows there is no such
/// value.
#[must_use = "the border is as wide as before once this is dropped"]
pub struct NarrowTopBorder {
    /// The window.
    #[cfg(windows)]
    window: HWND,
    /// Nothing can be put here.
    #[cfg(not(windows))]
    _never: Infallible,
}

impl fmt::Debug for NarrowTopBorder {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("NarrowTopBorder").finish_non_exhaustive()
    }
}

#[cfg(windows)]
impl NarrowTopBorder {
    /// Makes the upper border of `window`, which belongs to this thread, `height` logical pixels high.
    ///
    /// # Errors
    ///
    /// Returns the error of Windows when the window is gone or belongs to another thread.
    pub(crate) fn start(window: HWND, height: f32) -> io::Result<Self> {
        let bits = usize::try_from(height.to_bits()).map_err(io::Error::other)?;
        #[expect(unsafe_code, reason = "answering a message of a window begins with a call into comctl32, which Rust can only make as unsafe code")]
        // SAFETY: `answer` has the signature that Windows calls, and what it is given is a number, no address.
        let is_heard = unsafe { SetWindowSubclass(window, Some(answer), NUMBER, bits) };
        if is_heard == 0 { Err(io::Error::other("the window is gone or belongs to another thread")) } else { Ok(Self { window }) }
    }
}

#[cfg(windows)]
impl Drop for NarrowTopBorder {
    fn drop(&mut self) {
        #[expect(unsafe_code, reason = "answering a message of a window ends with a call into comctl32, which Rust can only make as unsafe code")]
        // SAFETY: the value cannot leave the thread of the window, because of its handle. When the window is gone the call fails.
        unsafe {
            RemoveWindowSubclass(self.window, Some(answer), NUMBER);
        }
    }
}

/// Returns whether a point `distance` physical pixels below the top of a window belongs to its upper border, which is `height` logical pixels high, on a
/// display of `dots_per_inch`.
#[cfg(windows)]
fn is_on_border(distance: i32, height: f32, dots_per_inch: u32) -> bool {
    let to_float = |number: Result<i16, _>| number.map_or(f32::INFINITY, f32::from);
    let scale_factor = to_float(i16::try_from(dots_per_inch)) / to_float(i16::try_from(USER_DEFAULT_SCREEN_DPI));
    to_float(i16::try_from(distance)) < (height * scale_factor).round()
}

/// Returns the point of a message, `x` and `y` in physical pixels of the screen, from what the message says as `point`.
#[cfg(windows)]
fn unpack(point: LPARAM) -> (i32, i32) {
    let [x_low, x_high, y_low, y_high, ..] = point.to_le_bytes();
    // Both halves have a sign: a monitor may be left of or above the first one.
    (i16::from_le_bytes([x_low, x_high]).into(), i16::from_le_bytes([y_low, y_high]).into())
}

/// Returns the message's form of the point `x`, `y`, or `None` for one that no message can say.
#[cfg(windows)]
fn pack(x: i32, y: i32) -> Option<LPARAM> {
    let ([x_low, x_high], [y_low, y_high]) = (i16::try_from(x).ok()?.to_le_bytes(), i16::try_from(y).ok()?.to_le_bytes());
    LPARAM::try_from(i32::from_le_bytes([x_low, x_high, y_low, y_high])).ok()
}

/// Returns how high the system's upper border is, in physical pixels, on a display of `dots_per_inch`.
#[cfg(windows)]
fn system_border(dots_per_inch: u32) -> i32 {
    let metric = |index| {
        #[expect(unsafe_code, reason = "asking how wide the system's borders are is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: the call takes numbers only and returns zero for one that it does not know.
        unsafe {
            GetSystemMetricsForDpi(index, dots_per_inch)
        }
    };
    metric(SM_CYSIZEFRAME).saturating_add(metric(SM_CXPADDEDBORDER))
}

/// Returns the point at which to ask what `window` has at `point`, right below the system's border, or `None` when `point` is on the upper border, which is
/// `height` logical pixels high.
#[cfg(windows)]
fn point_below_border(window: HWND, point: LPARAM, height: f32) -> Option<LPARAM> {
    let mut place = RECT::default();
    #[expect(unsafe_code, reason = "asking where a window is is a call into user32, which Rust can only make as unsafe code")]
    // SAFETY: `place` lives until the call returns, and a handle that is no window any more makes the call fail.
    let is_known = unsafe { GetWindowRect(window, &raw mut place) };
    #[expect(unsafe_code, reason = "asking how a window is scaled is a call into user32, which Rust can only make as unsafe code")]
    // SAFETY: the call takes a number only and returns zero for a handle that is no window any more.
    let dots_per_inch = unsafe { GetDpiForWindow(window) };
    let (x, y) = unpack(point);
    if is_known == 0 || is_on_border(y.saturating_sub(place.top), height, dots_per_inch) {
        return None;
    }
    // About a bar that Rustide draws, the answer does not depend on the height within it, because gpui goes by the pointer that it saw last. A bar that the
    // system draws goes on below its border, but not far, so this is as close to the border as it can be. gpui counts the border from one pixel further down.
    pack(x, place.top.saturating_add(system_border(dots_per_inch)).saturating_add(2))
}

/// Windows calls this with every message of `window`, with the height of the border as `bits`.
#[cfg(windows)]
#[expect(unsafe_code, reason = "Windows calls this function, which Rust can only declare as unsafe code")]
unsafe extern "system" fn answer(window: HWND, message: u32, first: WPARAM, second: LPARAM, number: usize, bits: usize) -> LRESULT {
    if message == WM_NCDESTROY {
        // SAFETY: the window still exists while it handles this message, its last one, and Windows asks for this call then.
        unsafe {
            RemoveWindowSubclass(window, Some(answer), number);
        }
    }
    // SAFETY: the message goes on as it came, as Windows asks for.
    let told = unsafe { DefSubclassProc(window, message, first, second) };
    if message != WM_NCHITTEST || u32::try_from(told) != Ok(HTTOP) {
        return told;
    }
    let height = u32::try_from(bits).map_or(0.0, f32::from_bits);
    match point_below_border(window, second, height) {
        // SAFETY: the message is the same but for its point, which is a number.
        Some(below) => unsafe { DefSubclassProc(window, message, first, below) },
        None => told,
    }
}

#[cfg(all(test, windows))]
#[path = "../tests/unit/narrow_top_border.rs"]
mod tests;
