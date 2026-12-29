//! Writing the result of a merge editor into its file and staging it (MERGEEDITOR-060, MERGEEDITOR-062, MERGEEDITOR-066, MERGEEDITOR-072).

use std::{
    fs::{self, File},
    io::{self, ErrorKind, Write as _},
    path::Path,
    slice,
};

use rustide_platform::replace_whole_file;
use rustide_workspace::FileFingerprint;

use crate::{
    AcceptedMerge, OperationOutcome,
    operation_run::{OperationRun, failed, zero_separated},
};

impl OperationRun {
    /// Writes the merged text of `merge` into its file, when that is still as it was and in conflict, and stages it. A file that was not written is not staged.
    pub(crate) fn accept_merge(&self, merge: &AcceptedMerge) -> Result<(), OperationOutcome> {
        let name = merge.path.to_shown_text();
        let file = self.path_on_disk(&merge.path).ok_or_else(|| failed(&format!("This computer has no name for the path {name}.")))?;
        if !self.has_stage(&merge.path, 2)? || !self.has_stage(&merge.path, 3)? {
            return Err(failed(&format!("{name} is not in conflict any more. Nothing was written.")));
        }
        let content = merge.encoding.try_encode(&merge.text.to_text()).map_err(|error| failed(&format!("Nothing was written to {name}: {error}")))?;
        let before = read_ordinary_file(&file).map_err(|error| failed(&format!("{name} could not be read, so nothing was written: {error}")))?;
        // The text can be there already when it was written before and could not be staged then.
        if before.as_ref() != Some(&content) {
            let changed = || failed(&format!("{name} has changed on the disk since its versions were read. Nothing was written."));
            if before.as_deref().map(FileFingerprint::of) != merge.expected {
                return Err(changed());
            }
            let written = match &before {
                Some(known) => replace_whole_file(None, &file, (known, &content)),
                None => File::create_new(&file).and_then(|mut created| created.write_all(&content)).map(|()| true),
            };
            if !written.map_err(|error| failed(&format!("{name} could not be written: {error}")))? {
                return Err(changed());
            }
        }
        // An operation runs once, so nothing is noted here yet.
        merge.written.get_or_init(|| FileFingerprint::of(&content));
        self.change(&["add", "--pathspec-from-file=-", "--pathspec-file-nul"], &zero_separated(slice::from_ref(&merge.path)))
    }
}

/// Returns what the file at `path` holds, or `None` when there is none.
///
/// # Errors
///
/// Returns why it could not be read, also for what is no ordinary file, such as a link: writing would reach another file then.
pub(crate) fn read_ordinary_file(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match path.symlink_metadata() {
        Ok(metadata) if metadata.is_file() => fs::read(path).map(Some),
        Ok(_) => Err(io::Error::other("it is no ordinary file")),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}
