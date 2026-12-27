//! Putting formatted text on the clipboard beside the plain text that is there (EDITOR-145).

#[cfg(windows)]
use std::{ffi::c_void, io, ptr, slice, thread, time::Duration};

#[cfg(windows)]
use windows_sys::{
    Win32::{
        Foundation::GlobalFree,
        System::{
            DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData},
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
        },
    },
    w,
};

/// The number that Windows documents for plain text in UTF-16 (`CF_UNICODETEXT`).
#[cfg(windows)]
const UNICODE_TEXT: u32 = 13;

/// How often the clipboard is tried while another program has it open.
#[cfg(windows)]
const ATTEMPTS: usize = 10;

/// How long to wait between two attempts.
#[cfg(windows)]
const PAUSE: Duration = Duration::from_millis(10);

/// Returns whether [`add_html_to_clipboard`] can do anything on this system. On Linux the program that offers the text has to offer its other forms with it,
/// which gpui, whose offer it is, cannot; for macOS nobody has built it.
pub const fn can_add_html_to_clipboard() -> bool {
    cfg!(windows)
}

/// Returns `fragment`, a piece of HTML, in the form that Windows documents for its clipboard: a head that says at which bytes the document and the piece begin
/// and end, and the document.
pub fn clipboard_html(fragment: &str) -> String {
    const BEFORE: &str = "<html><body><!--StartFragment-->";
    const AFTER: &str = "<!--EndFragment--></body></html>";
    let head = |start_html: usize, end_html: usize, start_fragment: usize, end_fragment: usize| {
        format!(
            "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n"
        )
    };
    // Every number has ten digits, so the head is as long with the right ones.
    let start_html = head(0, 0, 0, 0).len();
    let start_fragment = start_html.saturating_add(BEFORE.len());
    let end_fragment = start_fragment.saturating_add(fragment.len());
    let end_html = end_fragment.saturating_add(AFTER.len());
    format!("{}{BEFORE}{fragment}{AFTER}", head(start_html, end_html, start_fragment, end_fragment))
}

/// Puts `fragment`, a piece of HTML, on the clipboard beside `text`, the plain text that this program has put there. When the clipboard holds another text by
/// now, or HTML already, it stays as it is. Waits a moment while another program has the clipboard open, so it does not belong on the thread of the windows.
///
/// # Errors
///
/// Returns why the clipboard could not be opened or did not take the HTML.
#[cfg(windows)]
pub fn add_html_to_clipboard(text: &str, fragment: &str) -> io::Result<()> {
    #[expect(unsafe_code, reason = "naming a clipboard format is a call into user32, which Rust can only make as unsafe code")]
    // SAFETY: the name is a text that ends with a zero and lives as long as the program.
    let format = unsafe { RegisterClipboardFormatW(w!("HTML Format")) };
    if format == 0 {
        return Err(io::Error::last_os_error());
    }
    let _open = OpenedClipboard::open()?;
    #[expect(unsafe_code, reason = "asking for a clipboard format is a call into user32, which Rust can only make as unsafe code")]
    // SAFETY: the call takes only a number.
    let has_html = unsafe { IsClipboardFormatAvailable(format) } != 0;
    if has_html || !holds_text(text) {
        return Ok(());
    }
    let mut bytes = clipboard_html(fragment).into_bytes();
    bytes.push(0);
    put_bytes(format, &bytes)
}

/// Does nothing: this system has no way for it ([`can_add_html_to_clipboard`]).
///
/// # Errors
///
/// Always returns that it is not supported.
#[cfg(not(windows))]
pub fn add_html_to_clipboard(_text: &str, _fragment: &str) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "this system's clipboard takes no second form of a text"))
}

/// The clipboard while this thread has it open. Dropping it closes the clipboard.
#[cfg(windows)]
struct OpenedClipboard;

#[cfg(windows)]
impl OpenedClipboard {
    /// Opens the clipboard, trying again for a moment while another program has it.
    ///
    /// # Errors
    ///
    /// Returns why the last attempt failed.
    fn open() -> io::Result<Self> {
        let mut failure = io::Error::from(io::ErrorKind::TimedOut);
        for _ in 0..ATTEMPTS {
            #[expect(unsafe_code, reason = "opening the clipboard is a call into user32, which Rust can only make as unsafe code")]
            // SAFETY: no window has to be given; the clipboard belongs to this thread until it is closed.
            let is_open = unsafe { OpenClipboard(ptr::null_mut()) } != 0;
            if is_open {
                return Ok(Self);
            }
            failure = io::Error::last_os_error();
            thread::sleep(PAUSE);
        }
        Err(failure)
    }
}

#[cfg(windows)]
impl Drop for OpenedClipboard {
    fn drop(&mut self) {
        #[expect(unsafe_code, reason = "closing the clipboard is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: this thread opened the clipboard and closes it once.
        let _ = unsafe { CloseClipboard() };
    }
}

/// Returns whether the plain text on the open clipboard is `text`, whichever line breaks either has.
#[cfg(windows)]
fn holds_text(text: &str) -> bool {
    #[expect(unsafe_code, reason = "reading the clipboard gives a pointer to memory that belongs to it")]
    // SAFETY: the clipboard is open, so the memory stays there. It is read only as far as `GlobalSize` says that it goes, in whole UTF-16 units, for which
    // memory of `GlobalAlloc` is aligned, and is unlocked after the copy.
    let units = unsafe {
        let memory = GetClipboardData(UNICODE_TEXT);
        if memory.is_null() {
            return false;
        }
        let start = GlobalLock(memory).cast::<u16>();
        if start.is_null() {
            return false;
        }
        let units = slice::from_raw_parts(start, GlobalSize(memory) / size_of::<u16>()).to_vec();
        GlobalUnlock(memory);
        units
    };
    let held = String::from_utf16_lossy(units.split(|unit| *unit == 0).next().unwrap_or_default());
    held.replace("\r\n", "\n") == text.replace('\0', " ").replace("\r\n", "\n")
}

/// Puts `bytes` on the open clipboard as `format`, beside what is there.
///
/// # Errors
///
/// Returns why there was no memory for them, or why the clipboard did not take them.
#[cfg(windows)]
fn put_bytes(format: u32, bytes: &[u8]) -> io::Result<()> {
    #[expect(unsafe_code, reason = "the clipboard takes memory of the system, which is written through a pointer")]
    // SAFETY: the memory is as long as `bytes` and is written only while it is locked. The clipboard owns it once it has taken it; otherwise it is given back
    // here, once.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if memory.is_null() {
            return Err(io::Error::last_os_error());
        }
        let start: *mut c_void = GlobalLock(memory);
        if start.is_null() {
            let failure = io::Error::last_os_error();
            GlobalFree(memory);
            return Err(failure);
        }
        ptr::copy_nonoverlapping(bytes.as_ptr(), start.cast::<u8>(), bytes.len());
        GlobalUnlock(memory);
        if SetClipboardData(format, memory).is_null() {
            let failure = io::Error::last_os_error();
            GlobalFree(memory);
            return Err(failure);
        }
    }
    Ok(())
}
