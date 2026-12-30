//! Putting formatted text on the clipboard beside the plain text that is there (EDITOR-145).

#[cfg(windows)]
use std::io;

#[cfg(windows)]
use windows_sys::{Win32::System::DataExchange::RegisterClipboardFormatW, w};

#[cfg(windows)]
use crate::windows_clipboard::WindowsClipboard;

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
    let clipboard = WindowsClipboard::open()?;
    if clipboard.has(format) || !holds_text(&clipboard, text) {
        return Ok(());
    }
    let mut bytes = clipboard_html(fragment).into_bytes();
    bytes.push(0);
    clipboard.put_bytes(format, &bytes)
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

/// Returns whether the plain text on `clipboard` is `text`, whichever line breaks either has.
#[cfg(windows)]
fn holds_text(clipboard: &WindowsClipboard, text: &str) -> bool {
    let Some(bytes) = clipboard.bytes(UNICODE_TEXT) else { return false };
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    let held = String::from_utf16_lossy(units.split(|unit| *unit == 0).next().unwrap_or_default());
    held.replace("\r\n", "\n") == text.replace('\0', " ").replace("\r\n", "\n")
}
