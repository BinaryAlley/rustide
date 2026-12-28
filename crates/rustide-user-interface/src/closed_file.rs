//! Reading a file that is not open, for a change of several files, and checking that its new text can be written (RENAME-032).

use std::{
    fs::{self, File},
    path::Path,
};

use rustide_text::{EncodingDetection, TextEncoding};
use rustide_workspace::TextFile;

/// How many bytes a file that is not open can have at most to be changed, before and after (RENAME-032).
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

/// Checks, as far as that is known before, that the file at `path`, which is not open, can get the text `text` in `encoding`, and that it is read as this text
/// afterwards, so that the change can be taken back. Nothing is written. This asks the disk, so it belongs on a background thread.
///
/// # Errors
///
/// Returns why not, to follow the name of the file.
pub(crate) fn check_new_text(path: &Path, (text, encoding): (&str, TextEncoding), detection: EncodingDetection) -> Result<(), String> {
    let content = encoding.try_encode(text).map_err(|error| format!("cannot be written: {error}"))?;
    if u64::try_from(content.len()).map_or(true, |size| size > MAXIMUM_FILE_SIZE) {
        return Err("would be larger than 64 MB".to_owned());
    }
    // A code page can write characters whose bytes are also valid UTF-8, which nobody could tell apart later.
    let is_read_again = |way: EncodingDetection| way.decode_file(path, &content).is_ok_and(|decoded| decoded.text == text);
    if !is_read_again(detection) && !is_read_again(detection.switched()) {
        return Err("cannot be written: its new text would be taken for another one when it is read again".to_owned());
    }
    if fs::metadata(path).is_ok_and(|metadata| metadata.permissions().readonly()) {
        return Err("is write-protected".to_owned());
    }
    // Opening it changes nothing, and shows whether this user may write it and no other program keeps everybody from that.
    File::options().write(true).open(path).map(drop).map_err(|error| format!("cannot be written: {error}"))
}
