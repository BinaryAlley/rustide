//! Reading a file that is not open, for a change of several files (RENAME-032).

use std::{fs, path::Path};

use rustide_text::EncodingDetection;
use rustide_workspace::TextFile;

/// How many bytes a file that is not open can have at most to be changed (RENAME-032).
const MAXIMUM_FILE_SIZE: u64 = 64 * 1024 * 1024;

/// Reads the file at `path`, which is not open, so that it can be changed or the change can be shown. How its encoding is found is up to `detection`. This
/// reads the disk, so it belongs on a background thread.
///
/// # Errors
///
/// Returns why the file stands in the way, to follow its name: it cannot be read, or is too large to be changed. It is not read then.
pub fn read_closed_file(path: &Path, detection: EncodingDetection) -> Result<TextFile, String> {
    let size = fs::metadata(path).map_err(|error| format!("cannot be read: {error}"))?.len();
    if size > MAXIMUM_FILE_SIZE {
        return Err("is larger than 64 MB".to_owned());
    }
    TextFile::read_as(path, detection).map_err(|error| format!("cannot be read: {}", error.reason()))
}
