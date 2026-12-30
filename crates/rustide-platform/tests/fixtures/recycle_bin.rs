//! Recycle bins in folders of the tests, so that no test puts anything into the one of the person at the computer (FILEOP-052).

use std::path::Path;

use crate::RecycleBin;

/// Returns a bin in `folder`, which need not be there, in the layout of the freedesktop specification on every system. It keeps no item that is larger than
/// `largest_item` bytes.
pub fn recycle_bin_in(folder: &Path, largest_item: Option<u64>) -> RecycleBin {
    RecycleBin::in_folder(folder, largest_item)
}

/// Returns a bin that says that it has taken an item, and leaves it where it is.
pub const fn recycle_bin_that_only_says_so() -> RecycleBin {
    RecycleBin::that_only_says_so()
}

/// Returns a bin whose home folder is `home_trash`. Everything below one of `drives` counts as being on that drive.
#[cfg(target_os = "linux")]
pub fn recycle_bin_on_drives(home_trash: &Path, drives: &[&Path]) -> RecycleBin {
    RecycleBin::on_drives(home_trash, drives)
}
