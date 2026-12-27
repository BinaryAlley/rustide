//! Putting formatted text on the clipboard beside the plain text that is there (EDITOR-145).

#[cfg(windows)]
use std::{io, ptr, slice};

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
/// now, or HTML already, it stays as it is.
///
/// # Errors
///
/// Returns why the clipboard could not be opened, which is so for moments while another program has it open, or why it did not take the HTML.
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
    /// Opens the clipboard.
    ///
    /// # Errors
    ///
    /// Returns why it could not be opened, such as that another program has it open.
    fn open() -> io::Result<Self> {
        #[expect(unsafe_code, reason = "opening the clipboard is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: no window has to be given; the clipboard belongs to this thread until it is closed.
        let is_open = unsafe { OpenClipboard(ptr::null_mut()) } != 0;
        if is_open { Ok(Self) } else { Err(io::Error::last_os_error()) }
    }
}

#[cfg(windows)]
impl Drop for OpenedClipboard {
    fn drop(&mut self) {
        #[expect(unsafe_code, reason = "closing the clipboard is a call into user32, which Rust can only make as unsafe code")]
        // SAFETY: this thread opened the clipboard and closes it once.
        let _: i32 = unsafe { CloseClipboard() };
    }
}

/// Returns whether the plain text on the open clipboard is `text`, whichever line breaks either has.
#[cfg(windows)]
#[expect(unsafe_code, reason = "reading the clipboard gives a pointer to memory that belongs to it")]
fn holds_text(text: &str) -> bool {
    // SAFETY: the clipboard is open, and the call takes only a number.
    let memory = unsafe { GetClipboardData(UNICODE_TEXT) };
    if memory.is_null() {
        return false;
    }
    // SAFETY: the memory belongs to the clipboard, which stays open until this function has returned.
    let start = unsafe { GlobalLock(memory) }.cast::<u16>();
    if start.is_null() {
        return false;
    }
    // SAFETY: the memory is still there, as above.
    let size = unsafe { GlobalSize(memory) };
    // SAFETY: the memory is locked, is as long as its size says, and is aligned for UTF-16 units, as all memory of `GlobalAlloc` is. It is copied at once.
    let units = unsafe { slice::from_raw_parts(start, size / size_of::<u16>()) }.to_vec();
    // SAFETY: it was locked above, and nothing points into it any more.
    let _: i32 = unsafe { GlobalUnlock(memory) };
    let held = String::from_utf16_lossy(units.split(|unit| *unit == 0).next().unwrap_or_default());
    held.replace("\r\n", "\n") == text.replace('\0', " ").replace("\r\n", "\n")
}

/// Puts `bytes` on the open clipboard as `format`, beside what is there.
///
/// # Errors
///
/// Returns why there was no memory for them, or why the clipboard did not take them.
#[cfg(windows)]
#[expect(unsafe_code, reason = "the clipboard takes memory of the system, which is written through a pointer")]
fn put_bytes(format: u32, bytes: &[u8]) -> io::Result<()> {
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
