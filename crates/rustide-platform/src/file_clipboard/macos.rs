//! Files on the clipboard of macOS, whose items each have the address of a file.

use std::{io, path::PathBuf};

use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardTypeFileURL, NSPasteboardWriting};
use objc2_foundation::{NSArray, NSString, NSURL};
use parking_lot::Mutex;

use crate::{ClipboardMark, CopiedFiles};

/// The mark of the files that this program has cut last. The system has no form that says so.
static CUT: Mutex<Option<ClipboardMark>> = Mutex::new(None);

/// See [`crate::put_files_on_clipboard`].
pub(super) fn put(files: &CopiedFiles) -> io::Result<ClipboardMark> {
    let names: Option<Vec<&str>> = files.paths.iter().map(|path| path.to_str()).collect();
    let names = names.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the clipboard cannot hold a name that is no valid text"))?;
    let addresses: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> =
        names.into_iter().map(|name| ProtocolObject::from_retained(NSURL::fileURLWithPath(&NSString::from_str(name)))).collect();
    let clipboard = NSPasteboard::generalPasteboard();
    clipboard.clearContents();
    if !clipboard.writeObjects(&NSArray::from_retained_slice(&addresses)) {
        return Err(io::Error::other("the clipboard did not take the files"));
    }
    let put = mark();
    *CUT.lock() = files.is_cut.then_some(put);
    Ok(put)
}

/// See [`crate::files_on_clipboard`].
#[expect(clippy::unnecessary_wraps, reason = "reading can fail on the other systems")]
pub(super) fn files() -> io::Result<Option<CopiedFiles>> {
    let before = mark();
    let Some(items) = NSPasteboard::generalPasteboard().pasteboardItems() else { return Ok(None) };
    let paths: Vec<PathBuf> = items.iter().filter_map(|item| path_of(&item)).collect();
    Ok((!paths.is_empty()).then(|| CopiedFiles { paths, is_cut: *CUT.lock() == Some(before) }))
}

/// Returns the path of the file that `item` stands for, if it stands for one.
fn path_of(item: &NSPasteboardItem) -> Option<PathBuf> {
    #[expect(unsafe_code, reason = "the name of the form is a variable of the system's library")]
    // SAFETY: the library sets it before the program starts and never changes it.
    let form = unsafe { NSPasteboardTypeFileURL };
    let path = NSURL::URLWithString(&*item.stringForType(form)?)?.path()?;
    Some(PathBuf::from(path.to_string()))
}

/// See [`crate::clipboard_mark`].
pub(super) fn mark() -> ClipboardMark {
    ClipboardMark::new(u64::try_from(NSPasteboard::generalPasteboard().changeCount()).unwrap_or_default())
}

/// See [`crate::empty_clipboard`].
#[expect(clippy::unnecessary_wraps, reason = "emptying can fail on the other systems")]
pub(super) fn empty(held: ClipboardMark) -> io::Result<()> {
    if mark() == held {
        NSPasteboard::generalPasteboard().clearContents();
    }
    Ok(())
}
