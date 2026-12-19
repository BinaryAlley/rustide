//! The [`WindowMoveWatch`] type.

#[cfg(not(windows))]
use std::convert::Infallible;
use std::fmt;
#[cfg(windows)]
use std::{cell::Cell, io, mem::ManuallyDrop, ptr, rc::Rc};

#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::{GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_LBUTTON},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetMessagePos, KillTimer, PostMessageW, SetTimer, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_LBUTTONUP, WM_MOVING, WM_NCDESTROY, WM_TIMER,
        },
    },
};

#[cfg(windows)]
use crate::{PointerState, WindowMove};

/// How often the watch looks at the keys while the window is moved, in milliseconds: so often that guides come and go with Ctrl at once for the eye.
#[cfg(windows)]
const LOOK_INTERVAL: u32 = 30;

/// Hears how the user moves a window by its title bar, which the system does by itself. Dropping this ends it.
///
/// On other systems than Windows nothing says so, and there is no such value.
#[must_use = "nothing is heard any more once this is dropped"]
pub struct WindowMoveWatch {
    /// The window.
    #[cfg(windows)]
    window: HWND,
    /// What is called. [`hear`] has its address, so it stays until Windows has let go of that.
    #[cfg(windows)]
    listener: Rc<Listener>,
    /// Nothing can be put here.
    #[cfg(not(windows))]
    _never: Infallible,
}

impl fmt::Debug for WindowMoveWatch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("WindowMoveWatch").finish_non_exhaustive()
    }
}

/// How far a move of the window has come.
#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The user does not drag the window.
    Resting,
    /// The left button is down on the title bar or on a border, and the window has not moved yet.
    Pressed,
    /// The window has moved.
    Moving {
        /// Whether Ctrl was held when the last step was told.
        is_control_held: bool,
    },
}

/// What is called with each step of a move, and how far the move has come.
#[cfg(windows)]
struct Listener {
    /// How far the move has come.
    phase: Cell<Phase>,
    /// What is called.
    callback: Box<dyn Fn(WindowMove)>,
}

#[cfg(windows)]
impl WindowMoveWatch {
    /// Calls `callback` with each step of a move of `window`, which belongs to this thread, by its title bar.
    ///
    /// # Errors
    ///
    /// Returns the error of Windows when the window is gone or belongs to another thread.
    pub(crate) fn start(window: HWND, callback: impl Fn(WindowMove) + 'static) -> io::Result<Self> {
        let listener = Rc::new(Listener { phase: Cell::new(Phase::Resting), callback: Box::new(callback) });
        let address = Rc::as_ptr(&listener).expose_provenance();
        #[expect(unsafe_code, reason = "hearing the messages of a window begins with a call into comctl32, which Rust can only make as unsafe code")]
        // SAFETY: `hear` has the signature that Windows calls. The address stays valid until the call in `drop` or the end of the window, whichever is first.
        let is_heard = unsafe { SetWindowSubclass(window, Some(hear), address, address) };
        if is_heard == 0 { Err(io::Error::other("the window is gone or belongs to another thread")) } else { Ok(Self { window, listener }) }
    }
}

#[cfg(windows)]
impl Drop for WindowMoveWatch {
    fn drop(&mut self) {
        let address = Rc::as_ptr(&self.listener).expose_provenance();
        self.listener.rest(self.window, address);
        #[expect(unsafe_code, reason = "hearing the messages of a window ends with a call into comctl32, which Rust can only make as unsafe code")]
        // SAFETY: the value cannot leave the thread of the window, because of its `Rc`. When the window is gone the call fails, and `hear` was let go with it.
        unsafe {
            RemoveWindowSubclass(self.window, Some(hear), address);
        }
    }
}

#[cfg(windows)]
impl Listener {
    /// Takes note of `message` of `window`. The watch looks at the keys with the timer `timer` of the window.
    fn note(&self, window: HWND, message: u32, timer: usize) {
        match (message, self.phase.get()) {
            // A move with the keys, from the system menu, begins without the button.
            (WM_ENTERSIZEMOVE, _) => self.phase.set(if is_held(VK_LBUTTON) { Phase::Pressed } else { Phase::Resting }),
            (WM_MOVING, Phase::Pressed) => {
                look_with(window, timer);
                self.tell_step();
            }
            (WM_MOVING, Phase::Moving { .. }) => self.tell_step(),
            (WM_TIMER | WM_LBUTTONUP, Phase::Moving { .. }) if !is_held(VK_LBUTTON) => {
                self.rest(window, timer);
                release_again(window);
                (self.callback)(WindowMove::Ended(pointer_state()));
            }
            // The system sends nothing for a key while the pointer rests (DOCK-027).
            (WM_TIMER, Phase::Moving { is_control_held }) if is_held(VK_CONTROL) != is_control_held => self.tell_step(),
            (WM_EXITSIZEMOVE, Phase::Moving { .. }) => {
                self.rest(window, timer);
                // Esc ends the move with the button still down.
                (self.callback)(if is_held(VK_LBUTTON) { WindowMove::Cancelled } else { WindowMove::Ended(pointer_state()) });
            }
            (WM_EXITSIZEMOVE, Phase::Pressed) => self.phase.set(Phase::Resting),
            _ => {}
        }
    }

    /// Tells where the pointer is and what is held now, as a step of the move.
    fn tell_step(&self) {
        let state = pointer_state();
        self.phase.set(Phase::Moving { is_control_held: state.is_control_held });
        (self.callback)(WindowMove::Moved(state));
    }

    /// Forgets the move of `window`, if there is one, and stops its timer `timer`.
    fn rest(&self, window: HWND, timer: usize) {
        if matches!(self.phase.replace(Phase::Resting), Phase::Moving { .. }) {
            #[expect(unsafe_code, reason = "ending a timer is a call into user32, which Rust can only make as unsafe code")]
            // SAFETY: the call takes numbers only, and fails when the window or the timer is gone.
            unsafe {
                KillTimer(window, timer);
            }
        }
    }
}

/// Starts the timer `timer` of `window`, with which the watch looks at the keys. Without it, which happens only when Windows has no timer left, a key counts
/// from the next step on.
#[cfg(windows)]
fn look_with(window: HWND, timer: usize) {
    #[expect(unsafe_code, reason = "starting a timer is a call into user32, which Rust can only make as unsafe code")]
    // SAFETY: the window belongs to this thread, and no function is given, so that the timer comes as a message.
    unsafe {
        SetTimer(window, timer, LOOK_INTERVAL, None);
    }
}

/// Tells `window` once more that the left button was let go. Whoever took the first release out of the messages, as gpui does when its tasks take long, kept it
/// from the move of the system, and the window would go on following the pointer.
#[cfg(windows)]
fn release_again(window: HWND) {
    #[expect(unsafe_code, reason = "posting a message is a call into user32, which Rust can only make as unsafe code")]
    // SAFETY: the window belongs to this thread, and the message has no pointers.
    unsafe {
        PostMessageW(window, WM_LBUTTONUP, 0, 0);
    }
}

/// Returns where the pointer was and whether Ctrl was held at the message that this thread has taken last.
#[cfg(windows)]
fn pointer_state() -> PointerState {
    #[expect(unsafe_code, reason = "asking for the pointer is a call into user32, which Rust can only make as unsafe code")]
    // SAFETY: the call takes nothing.
    let position = unsafe { GetMessagePos() };
    // Both halves have a sign: a monitor may be left of or above the first one.
    let [x_low, x_high, y_low, y_high] = position.to_le_bytes();
    PointerState { x: i16::from_le_bytes([x_low, x_high]).into(), y: i16::from_le_bytes([y_low, y_high]).into(), is_control_held: is_held(VK_CONTROL) }
}

/// Returns whether `key` was held at the message that this thread has taken last.
#[cfg(windows)]
fn is_held(key: VIRTUAL_KEY) -> bool {
    #[expect(unsafe_code, reason = "asking for a key is a call into user32, which Rust can only make as unsafe code")]
    // SAFETY: the call takes a number only.
    let state = unsafe { GetKeyState(key.into()) };
    state < 0
}

/// Windows calls this with every message of `window`, with the address of the [`Listener`] as `address` and `same_address`, which is also the number of the
/// timer.
#[cfg(windows)]
#[expect(unsafe_code, reason = "Windows calls this function with the address of the listener, which Rust can only follow in unsafe code")]
unsafe extern "system" fn hear(window: HWND, message: u32, first: WPARAM, second: LPARAM, same_address: usize, address: usize) -> LRESULT {
    // SAFETY: the address came from an `Rc` that the watch still has, since it lets go of `hear` first. That one is only lent here, so it is not dropped.
    let lent = ManuallyDrop::new(unsafe { Rc::from_raw(ptr::with_exposed_provenance::<Listener>(address)) });
    // A callback may drop the watch, and the listener must stay until it returns.
    let listener = Rc::clone(&lent);
    let is_own_timer = message == WM_TIMER && first == address;
    if message != WM_TIMER || is_own_timer {
        listener.note(window, message, address);
    }
    if is_own_timer {
        return 0;
    }
    if message == WM_NCDESTROY {
        listener.rest(window, address);
        // SAFETY: the window still exists while it handles this message, its last one, and Windows asks for this call then.
        unsafe {
            RemoveWindowSubclass(window, Some(hear), same_address);
        }
    }
    // SAFETY: the message goes on as it came, as Windows asks for.
    unsafe { DefSubclassProc(window, message, first, second) }
}

#[cfg(all(test, windows))]
#[path = "../tests/unit/window_move_watch.rs"]
mod tests;
