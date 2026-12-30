//! Files on the clipboard of Windows, in the forms that Microsoft documents for the clipboard of its shell.

use std::{
    ffi::OsString,
    io,
    os::windows::ffi::{OsStrExt as _, OsStringExt as _},
    path::PathBuf,
};

use windows_sys::{Win32::System::DataExchange::RegisterClipboardFormatW, w};

use crate::{
    ClipboardMark, CopiedFiles,
    file_list_forms::{drop_effect, drop_files, is_moving_effect, names_of_drop_files},
    windows_clipboard::WindowsClipboard,
};

/// The number that Windows documents for a list of files (`CF_HDROP`).
const FILE_LIST: u32 = 15;

/// See [`crate::put_files_on_clipboard`].
pub(super) fn put(files: &CopiedFiles) -> io::Result<ClipboardMark> {
    let effect_format = effect_format()?;
    let names: Vec<Vec<u16>> = files.paths.iter().map(|path| path.as_os_str().encode_wide().collect()).collect();
    let list = drop_files(&names);
    {
        let clipboard = WindowsClipboard::open()?;
        clipboard.empty()?;
        // The effect goes first: a list without it would be copied where it should be moved.
        clipboard.put_bytes(effect_format, &drop_effect(files.is_cut))?;
        clipboard.put_bytes(FILE_LIST, &list)?;
    }
    Ok(mark())
}

/// See [`crate::files_on_clipboard`].
pub(super) fn files() -> io::Result<Option<CopiedFiles>> {
    let effect_format = effect_format()?;
    let clipboard = WindowsClipboard::open()?;
    // Asking for a list that is not there could have Windows make one from something else.
    if !clipboard.has(FILE_LIST) {
        return Ok(None);
    }
    let names = clipboard.bytes(FILE_LIST).and_then(|bytes| names_of_drop_files(&bytes)).unwrap_or_default();
    if names.is_empty() {
        return Ok(None);
    }
    let is_cut = clipboard.has(effect_format) && clipboard.bytes(effect_format).is_some_and(|bytes| is_moving_effect(&bytes));
    Ok(Some(CopiedFiles { paths: names.iter().map(|name| PathBuf::from(OsString::from_wide(name))).collect(), is_cut }))
}

/// See [`crate::clipboard_mark`].
pub(super) fn mark() -> ClipboardMark {
    ClipboardMark::new(u64::from(WindowsClipboard::sequence_number()))
}

/// See [`crate::empty_clipboard`].
pub(super) fn empty(held: ClipboardMark) -> io::Result<()> {
    let clipboard = WindowsClipboard::open()?;
    // Nobody else can change it while it is open here.
    if mark() == held { clipboard.empty() } else { Ok(()) }
}

/// Returns the number of the form that says which effect pasting should have.
///
/// # Errors
///
/// Returns why Windows has no number for it.
fn effect_format() -> io::Result<u32> {
    #[expect(unsafe_code, reason = "naming a clipboard format is a call into user32, which Rust can only make as unsafe code")]
    // SAFETY: the name is a text that ends with a zero and lives as long as the program.
    let format = unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) };
    if format == 0 { Err(io::Error::last_os_error()) } else { Ok(format) }
}
