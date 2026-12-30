//! The [`WindowsClipboard`] type.

use std::{io, ptr, slice};

use windows_sys::Win32::{
    Foundation::GlobalFree,
    System::{
        DataExchange::{
            CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
        },
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
    },
};

/// The clipboard while this thread has it open. Dropping it closes the clipboard.
#[derive(Debug)]
pub(crate) struct WindowsClipboard;

impl WindowsClipboard {
    /// Opens the clipboard.
    ///
    /// # Errors
    ///
    /// Returns why it could not be opened, such as that another program has it open.
    pub(crate) fn open() -> io::Result<Self> {
        #[expect(unsafe_code, reason = "opening the clipboard is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: no window has to be given; the clipboard belongs to this thread until it is closed.
        let is_open = unsafe { OpenClipboard(ptr::null_mut()) } != 0;
        if is_open { Ok(Self) } else { Err(io::Error::last_os_error()) }
    }

    /// Returns the number that Windows gives to what the clipboard holds, another one after each change. The clipboard need not be open.
    pub(crate) fn sequence_number() -> u32 {
        #[expect(unsafe_code, reason = "asking for the number is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: the call takes nothing and can be made at any time.
        unsafe {
            GetClipboardSequenceNumber()
        }
    }

    /// Takes everything off the clipboard.
    ///
    /// # Errors
    ///
    /// Returns why that failed.
    #[expect(clippy::unused_self, reason = "the clipboard has to be open, which having this value proves")]
    pub(crate) fn empty(&self) -> io::Result<()> {
        #[expect(unsafe_code, reason = "emptying the clipboard is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: this thread has the clipboard open.
        let is_empty = unsafe { EmptyClipboard() } != 0;
        if is_empty { Ok(()) } else { Err(io::Error::last_os_error()) }
    }

    /// Returns whether the clipboard holds something as `format`.
    #[expect(clippy::unused_self, reason = "the clipboard has to be open, which having this value proves")]
    pub(crate) fn has(&self, format: u32) -> bool {
        #[expect(unsafe_code, reason = "asking for a clipboard format is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: the call takes only a number.
        let is_there = unsafe { IsClipboardFormatAvailable(format) } != 0;
        is_there
    }

    /// Returns what the clipboard holds as `format`, which has to be one whose data is memory, or `None` when it holds nothing as that.
    #[expect(clippy::unused_self, reason = "the clipboard has to be open, which having this value proves")]
    #[expect(unsafe_code, reason = "reading the clipboard gives a pointer to memory that belongs to it")]
    pub(crate) fn bytes(&self, format: u32) -> Option<Vec<u8>> {
        // SAFETY: the clipboard is open, and the call takes only a number.
        let memory = unsafe { GetClipboardData(format) };
        if memory.is_null() {
            return None;
        }
        // SAFETY: the memory belongs to the clipboard, which stays open until this function has returned.
        let start = unsafe { GlobalLock(memory) }.cast::<u8>();
        if start.is_null() {
            return None;
        }
        // SAFETY: the memory is still there, as above.
        let size = unsafe { GlobalSize(memory) };
        // SAFETY: the memory is locked and is as long as its size says. It is copied at once.
        let bytes = unsafe { slice::from_raw_parts(start, size) }.to_vec();
        // SAFETY: it was locked above, and nothing points into it any more.
        let _: i32 = unsafe { GlobalUnlock(memory) };
        Some(bytes)
    }

    /// Puts `bytes` on the clipboard as `format`, beside what is there.
    ///
    /// # Errors
    ///
    /// Returns why there was no memory for them, or why the clipboard did not take them.
    #[expect(clippy::unused_self, reason = "the clipboard has to be open, which having this value proves")]
    #[expect(unsafe_code, reason = "the clipboard takes memory of the system, which is written through a pointer")]
    pub(crate) fn put_bytes(&self, format: u32, bytes: &[u8]) -> io::Result<()> {
        // SAFETY: the call takes only numbers.
        let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) };
        if memory.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the memory was allocated above and belongs to this function.
        let start = unsafe { GlobalLock(memory) }.cast::<u8>();
        let is_taken = !start.is_null() && {
            // SAFETY: the memory is locked and at least as long as `bytes`, and nothing else knows it.
            unsafe {
                ptr::copy_nonoverlapping(bytes.as_ptr(), start, bytes.len());
            }
            // SAFETY: it was locked above, and nothing is written to it any more.
            let _: i32 = unsafe { GlobalUnlock(memory) };
            // SAFETY: the clipboard is open, and the memory is unlocked and moveable, as it has to be. The clipboard owns it once it has taken it.
            !unsafe { SetClipboardData(format, memory) }.is_null()
        };
        if is_taken {
            return Ok(());
        }
        let failure = io::Error::last_os_error();
        // SAFETY: the clipboard has not taken the memory, so it still belongs to this function, which gives it back once.
        unsafe {
            GlobalFree(memory);
        }
        Err(failure)
    }
}

impl Drop for WindowsClipboard {
    fn drop(&mut self) {
        #[expect(unsafe_code, reason = "closing the clipboard is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: this thread opened the clipboard and closes it once.
        let _: i32 = unsafe { CloseClipboard() };
    }
}
