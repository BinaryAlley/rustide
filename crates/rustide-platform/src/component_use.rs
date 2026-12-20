//! The [`ComponentUse`] type.

use std::io;

use windows::Win32::{
    Foundation::RPC_E_CHANGED_MODE,
    System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize},
};

/// The permission of this thread to use components of Windows, which is given back when this is dropped. It must not leave the thread.
pub(crate) struct ComponentUse {
    /// Whether there is something to give back.
    is_started_here: bool,
}

impl ComponentUse {
    /// Gets the permission. A thread that has it in another way already, such as one that the user interface toolkit has set up, keeps that.
    ///
    /// # Errors
    ///
    /// Returns the error of Windows when the thread cannot use components.
    pub(crate) fn start() -> io::Result<Self> {
        #[expect(unsafe_code, reason = "using components of Windows begins with a call that Rust can only make as unsafe code")]
        // SAFETY: the call takes no data. It is undone on the same thread, since this type stays inside the function that starts it.
        let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        if result == RPC_E_CHANGED_MODE {
            return Ok(Self { is_started_here: false });
        }
        result.ok()?;
        Ok(Self { is_started_here: true })
    }
}

impl Drop for ComponentUse {
    fn drop(&mut self) {
        if self.is_started_here {
            #[expect(unsafe_code, reason = "using components of Windows ends with a call that Rust can only make as unsafe code")]
            // SAFETY: the call in `start` succeeded on this thread, and every component got since then is gone.
            unsafe {
                CoUninitialize();
            }
        }
    }
}
