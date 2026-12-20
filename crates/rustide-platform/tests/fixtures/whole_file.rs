//! Saves that stop on their way, as a crash leaves them (FILECMD-042).

use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

use crate::{SavesFolder, whole_file::RunningSave};

/// How far a save has come (FILECMD-042).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveStep {
    /// The temporary file is there and empty.
    Created,
    /// It holds the first half of the new text.
    PartlyWritten,
    /// It holds the whole new text, which is on the disk.
    Written,
    /// Its name says that it is complete.
    MarkedComplete,
    /// The file itself is gone, and the temporary one does not have its name yet. Only Windows has this moment; elsewhere the fixture makes it.
    NameMissing,
}

impl SaveStep {
    /// Every step, in the order in which a save takes them.
    pub const ALL: [Self; 5] = [Self::Created, Self::PartlyWritten, Self::Written, Self::MarkedComplete, Self::NameMissing];
}

/// A save that stands still at a [`SaveStep`]. As long as this lives the save counts as running, in this process as well. Dropping it is the crash: everything
/// stays on the disk as it is.
#[derive(Debug)]
#[must_use]
pub struct HeldSave {
    /// Where the temporary file is.
    temporary_path: PathBuf,
    /// What shows others that the save is running.
    _held: Option<File>,
}

impl HeldSave {
    /// Returns where the temporary file is.
    pub fn temporary_path(&self) -> &Path {
        &self.temporary_path
    }
}

/// Saves `content` to the file at `path` as [`write_whole_file`](crate::write_whole_file) does, and stops after the step `until`.
///
/// # Errors
///
/// Returns why the save could not come that far.
pub fn start_whole_file(path: &Path, content: &[u8], until: SaveStep) -> io::Result<HeldSave> {
    stop_at(RunningSave::start(path, content, None)?, content, until)
}

/// Saves `content` to the file at `path` as [`write_whole_file_through`](crate::write_whole_file_through) does, and stops after the step `until`. The folder
/// `saves` is created first when it is missing.
///
/// # Errors
///
/// Returns why the save could not come that far.
pub fn start_whole_file_through(saves: &SavesFolder, path: &Path, content: &[u8], until: SaveStep) -> io::Result<HeldSave> {
    fs::create_dir_all(saves.path())?;
    stop_at(RunningSave::start(path, content, Some(saves))?, content, until)
}

/// Takes the steps of `save` up to `until`.
///
/// # Errors
///
/// Returns why one of them was not possible.
fn stop_at(mut save: RunningSave, content: &[u8], until: SaveStep) -> io::Result<HeldSave> {
    match until {
        SaveStep::Created => {}
        SaveStep::PartlyWritten => fs::write(save.temporary.path(), content.get(..content.len() / 2).unwrap_or_default())?,
        SaveStep::Written => save.write(content)?,
        SaveStep::MarkedComplete | SaveStep::NameMissing => {
            save.write(content)?;
            save.mark_complete(content)?;
        }
    }
    if until == SaveStep::NameMissing && save.target.exists() {
        fs::remove_file(&save.target)?;
    }
    let temporary_path = save.temporary.path().to_path_buf();
    Ok(HeldSave { temporary_path, _held: save.leave() })
}
