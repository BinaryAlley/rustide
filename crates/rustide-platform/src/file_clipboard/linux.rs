//! Files on the clipboard of a Linux desktop. There a program does not hand over what it copies: it offers it, and answers whoever pastes it.
//!
//! Wayland comes first, through its protocol for programs that work with the clipboard without a window of their own. Desktops without that protocol, such as
//! GNOME, keep the clipboard of X11 the same as their own, so that one serves for them, as it does for a desktop with X11.

mod wayland;
mod x11;

use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use crate::{
    ClipboardMark, CopiedFiles,
    file_list_forms::{address_list, file_manager_list, files_of_file_manager, paths_of_addresses},
};

/// The form that names every kind of file, which every file manager reads.
const ADDRESSES: &str = "text/uri-list";

/// The form of GNOME's and other file managers, which says whether the files were cut.
const FILE_MANAGER_LIST: &str = "x-special/gnome-copied-files";

/// The form in which KDE's file manager says that the files of [`ADDRESSES`] were cut: `1`.
const IS_CUT: &str = "application/x-kde-cutselection";

/// How long a program that offers something has to hand it over.
const PATIENCE: Duration = Duration::from_secs(2);

/// Counts what this program has put on the clipboard, and that it was replaced there.
static CHANGES: AtomicU64 = AtomicU64::new(0);

/// What is offered: the name of each form and its bytes.
type Forms = Arc<Vec<(&'static str, Vec<u8>)>>;

/// Something that reads the clipboard in the form with a name, or returns `None` when it does not have that form.
type FormReader<'reader> = &'reader mut dyn FnMut(&str) -> io::Result<Option<Vec<u8>>>;

/// Something that is told that another program has put something on the clipboard.
type OnReplaced = Box<dyn FnOnce() + Send>;

/// See [`crate::put_files_on_clipboard`].
pub(super) fn put(files: &CopiedFiles) -> io::Result<ClipboardMark> {
    let forms: Forms = Arc::new(vec![
        (FILE_MANAGER_LIST, file_manager_list(&files.paths, files.is_cut).into_bytes()),
        (ADDRESSES, address_list(&files.paths).into_bytes()),
        (IS_CUT, if files.is_cut { b"1".to_vec() } else { b"0".to_vec() }),
    ]);
    let number = CHANGES.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    let on_replaced = move || -> OnReplaced {
        Box::new(move || {
            // Once this program has put something else there, that has a number of its own.
            let _: Result<u64, u64> = CHANGES.compare_exchange(number, number.wrapping_add(1), Ordering::SeqCst, Ordering::SeqCst);
        })
    };
    if !wayland::put(&forms, on_replaced())? {
        x11::put(forms, on_replaced())?;
    }
    Ok(ClipboardMark::new(number))
}

/// See [`crate::files_on_clipboard`].
pub(super) fn files() -> io::Result<Option<CopiedFiles>> {
    match wayland::read(&mut files_from)? {
        Some(found) => Ok(found),
        None => x11::read(&mut files_from),
    }
}

/// Returns the files that `read` finds on the clipboard, if there are any.
///
/// # Errors
///
/// Returns why the program that offers them did not hand them over.
fn files_from(read: FormReader<'_>) -> io::Result<Option<CopiedFiles>> {
    let of_file_manager = read(FILE_MANAGER_LIST)?.and_then(|bytes| files_of_file_manager(&String::from_utf8_lossy(&bytes)));
    let (paths, is_cut) = match of_file_manager {
        Some(found) => found,
        None => {
            let paths = read(ADDRESSES)?.map(|bytes| paths_of_addresses(&String::from_utf8_lossy(&bytes))).unwrap_or_default();
            let is_cut = !paths.is_empty() && read(IS_CUT)?.is_some_and(|bytes| bytes.starts_with(b"1"));
            (paths, is_cut)
        }
    };
    Ok((!paths.is_empty()).then_some(CopiedFiles { paths, is_cut }))
}

/// See [`crate::clipboard_mark`].
pub(super) fn mark() -> ClipboardMark {
    ClipboardMark::new(CHANGES.load(Ordering::SeqCst))
}

/// See [`crate::empty_clipboard`].
pub(super) fn empty(held: ClipboardMark) -> io::Result<()> {
    if mark() != held || wayland::empty()? { Ok(()) } else { x11::empty() }
}
