//! The [`TaskbarButtonWatch`] type.

#[cfg(not(windows))]
use std::convert::Infallible;
use std::fmt;
#[cfg(windows)]
use std::{io, mem::ManuallyDrop, ptr, rc::Rc};

#[cfg(windows)]
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::{
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{RegisterWindowMessageW, WM_NCDESTROY},
        },
    },
    w,
};

/// Hears when the system has made the button of a window in the taskbar, which it does again when the taskbar was started anew. Dropping this ends it.
///
/// On other systems than Windows nothing says so, and there is no such value.
#[must_use = "nothing is heard any more once this is dropped"]
pub struct TaskbarButtonWatch {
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

impl fmt::Debug for TaskbarButtonWatch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("TaskbarButtonWatch").finish_non_exhaustive()
    }
}

/// What is called when a message comes.
#[cfg(windows)]
struct Listener {
    /// The number of the message.
    message: u32,
    /// What is called.
    callback: Box<dyn Fn()>,
}

#[cfg(windows)]
impl TaskbarButtonWatch {
    /// Calls `callback` each time `window`, which belongs to this thread, gets a button.
    ///
    /// # Errors
    ///
    /// Returns the error of Windows when the window is gone or belongs to another thread.
    pub(crate) fn start(window: HWND, callback: impl Fn() + 'static) -> io::Result<Self> {
        #[expect(unsafe_code, reason = "asking for the number of a message is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: the name is static and ends with a zero.
        let message = unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) };
        if message == 0 {
            return Err(io::Error::last_os_error());
        }
        let listener = Rc::new(Listener { message, callback: Box::new(callback) });
        let address = Rc::as_ptr(&listener).expose_provenance();
        #[expect(unsafe_code, reason = "hearing the messages of a window begins with a call into comctl32, which Rust can only make as unsafe code")]
        // SAFETY: `hear` has the signature that Windows calls. The address stays valid until the call in `drop` or the end of the window, whichever is first.
        let is_heard = unsafe { SetWindowSubclass(window, Some(hear), address, address) };
        if is_heard == 0 { Err(io::Error::other("the window is gone or belongs to another thread")) } else { Ok(Self { window, listener }) }
    }
}

#[cfg(windows)]
impl Drop for TaskbarButtonWatch {
    fn drop(&mut self) {
        let address = Rc::as_ptr(&self.listener).expose_provenance();
        #[expect(unsafe_code, reason = "hearing the messages of a window ends with a call into comctl32, which Rust can only make as unsafe code")]
        // SAFETY: the value cannot leave the thread of the window, because of its `Rc`. When the window is gone the call fails, and `hear` was let go with it.
        unsafe {
            RemoveWindowSubclass(self.window, Some(hear), address);
        }
    }
}

/// Windows calls this with every message of `window`, with the address of the [`Listener`] as `address` and `same_address`.
#[cfg(windows)]
#[expect(unsafe_code, reason = "Windows calls this function with the address of the listener, which Rust can only follow in unsafe code")]
unsafe extern "system" fn hear(window: HWND, message: u32, first: WPARAM, second: LPARAM, same_address: usize, address: usize) -> LRESULT {
    // SAFETY: the address came from an `Rc` that the watch still has, since it lets go of `hear` first. That one is only lent here, so it is not dropped.
    let lent = ManuallyDrop::new(unsafe { Rc::from_raw(ptr::with_exposed_provenance::<Listener>(address)) });
    // A callback may drop the watch, and the listener must stay until it returns.
    let listener = Rc::clone(&lent);
    if message == listener.message {
        (listener.callback)();
    }
    if message == WM_NCDESTROY {
        // SAFETY: the window still exists while it handles this message, its last one, and Windows asks for this call then.
        unsafe {
            RemoveWindowSubclass(window, Some(hear), same_address);
        }
    }
    // SAFETY: the message goes on as it came, as Windows asks for.
    unsafe { DefSubclassProc(window, message, first, second) }
}

#[cfg(all(test, windows))]
#[path = "../tests/unit/taskbar_button_watch.rs"]
mod tests;
