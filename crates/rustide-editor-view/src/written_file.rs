//! Writing the text of a document into another file than its own (specs/shell/file-commands.md, FILECMD-048, FILECMD-050 and FILECMD-052).

use std::path::{Path, PathBuf};

use rustide_platform::{PathDestination, has_ordinary_file_name};
use rustide_user_interface::{SaveTarget, WaitingAccess};
use rustide_workspace::{FileFingerprint, FileSave, SolutionSaves};

use crate::editor_view::SavedText;

/// A file that a document's text was just written into, with what the document needs to become the one of that file.
pub(crate) struct WrittenFile {
    /// The file.
    pub(crate) path: PathBuf,
    /// Where the path leads.
    pub(crate) destination: Option<PathDestination>,
    /// The fingerprint of what the file holds now.
    pub(crate) fingerprint: FileFingerprint,
    /// The text that was written.
    pub(crate) text: SavedText,
}

/// Writes `text` to the file of `target` with `saves`, on behalf of the one whom `access` is of. Returns `None` when the file is there with another content and
/// may not be replaced; nothing is written then. Whether that one may still write is asked again right before the file is put in place. This reads and writes
/// the disk, so it runs on a background thread.
///
/// # Errors
///
/// Returns why nothing was written: the name is that of no ordinary file, the folder is not there, or the file cannot be written or may not be.
pub(crate) fn write_new_file(target: SaveTarget, text: SavedText, access: &WaitingAccess, saves: &SolutionSaves) -> Result<Option<WrittenFile>, String> {
    let SaveTarget { path, may_replace } = target;
    if !has_ordinary_file_name(&path) {
        return Err("its name is not one that an ordinary file can have".to_owned());
    }
    let place = access.place_to_write(&path)?;
    // A save creates the folders that its file needs, which nobody has asked for here.
    if !place.parent().is_some_and(Path::is_dir) {
        return Err("its folder is not there".to_owned());
    }
    let check = |is_replacing: bool| access.check_place(&place, is_replacing);
    let mut known = Vec::new();
    let fingerprint = loop {
        match saves.save_if_allowed(&place, (&text.text, text.encoding), &known, &check).map_err(|error| error.reason())? {
            FileSave::Saved(fingerprint) => break fingerprint,
            // What is there is replaced, whatever it is by the time it is written.
            FileSave::Changed(found) if may_replace && !known.contains(&found) => known.push(found),
            FileSave::Changed(_) => return Ok(None),
        }
    };
    let destination = access.files().follow(&path).ok();
    Ok(Some(WrittenFile { path, destination, fingerprint, text }))
}
