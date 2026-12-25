//! Finds out how the files of copies that were left behind are now, without waiting long for a drive that does not answer (RECOVER-033).

use std::{collections::HashMap, path::PathBuf, time::Duration};

use futures_channel::oneshot::Canceled;
use gpui::{App, AppContext as _, AsyncApp, Entity, Task};
use rustide_platform::PathDestination;
use rustide_workspace::{CopyDiskState, FileComparison, LeftCopy, RecoveryError};

use crate::{
    UnsavedWork,
    found_files::{answers_within, ask_drives},
    offered_copy::OfferedCopy,
    recovery_keeper::{HeldCopies, ListedCopy},
};

/// How long the files of copies are waited for. That is longer than for finding out whether files are there (SOLSTATE-033), because these are read in full.
const PATIENCE: Duration = Duration::from_secs(5);

/// What there is of copies that others have left behind.
#[derive(Debug)]
pub(crate) struct FoundCopies {
    /// The copies.
    pub(crate) copies: Vec<OfferedCopy>,
    /// Whether another Rustide seemed to run, which can also be one that has just crashed (RECOVER-022).
    pub(crate) is_another_running: bool,
}

/// A file to look at.
#[derive(Debug, Clone)]
pub(crate) struct FileOfCopy {
    /// Its path.
    pub(crate) path: PathBuf,
    /// What to compare it with, or `None` when the copy cannot be read, so that there is nothing to compare.
    pub(crate) comparison: Option<FileComparison>,
}

/// How a file is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileOnDisk {
    /// How it stands to the copy, or `None` when nothing was compared.
    pub(crate) state: Option<CopyDiskState>,
    /// Where its path leads, or `None` when nobody knows.
    pub(crate) destination: Option<PathDestination>,
}

/// Looks in the background at `files`, of which `None` is a document that has no file, and returns how each is. A file whose drive has not answered in time
/// counts as one that cannot be read.
pub(crate) fn look_at_files(files: Vec<Option<FileOfCopy>>, app: &App) -> Task<Vec<Option<FileOnDisk>>> {
    let has_file: Vec<bool> = files.iter().map(Option::is_some).collect();
    let wanted = files.into_iter().enumerate().filter_map(|(index, file)| file.map(|wanted| (wanted.path.clone(), (index, wanted)))).collect();
    let looking = answers_within(PATIENCE, ask_drives(wanted, |(index, file)| (index, look_at(&file)), app), app);
    app.background_spawn(async move {
        let mut found: HashMap<usize, FileOnDisk> = looking.await.into_iter().collect();
        let answer = |(index, is_file): (usize, bool)| is_file.then(|| found.remove(&index).unwrap_or_else(FileOnDisk::unanswered));
        has_file.into_iter().enumerate().map(answer).collect()
    })
}

/// Looks for the copies that others have left behind, and lets the keeper of `work` hold them. Those go that the user decided against more than `days` days ago
/// (RECOVER-050), and those whose file holds their text already (RECOVER-033).
///
/// # Errors
///
/// Returns why nobody can tell what there is, or that Rustide is exiting.
pub(crate) async fn find_copies(days: u16, work: &Entity<UnsavedWork>, app: &mut AsyncApp) -> Result<Result<FoundCopies, RecoveryError>, Canceled> {
    let find = app.update(|read_app| work.read(read_app).keeper().ask(|copies| copies.store.left_finder())).await?;
    let holding =
        app.update(|read_app| work.read(read_app).keeper().ask_left(move |held| held.find(find, days).map(|()| (held.list(), held.is_another_running()))));
    let (listed, is_another_running) = match holding.await? {
        Ok(found) => found,
        Err(error) => return Ok(Err(error)),
    };
    Ok(Ok(FoundCopies { copies: describe(listed, work, app).await, is_another_running }))
}

/// Returns the copies that the keeper of `work` holds now. Those go whose file holds their text already (RECOVER-033).
///
/// # Errors
///
/// Returns that Rustide is exiting.
pub(crate) async fn list_copies(work: &Entity<UnsavedWork>, app: &mut AsyncApp) -> Result<Vec<OfferedCopy>, Canceled> {
    let listed = app.update(|read_app| work.read(read_app).keeper().ask_left(HeldCopies::list)).await?;
    Ok(describe(listed, work, app).await)
}

/// Returns `listed` as they are offered, with how their files are.
async fn describe(listed: Vec<ListedCopy>, work: &Entity<UnsavedWork>, app: &mut AsyncApp) -> Vec<OfferedCopy> {
    let (copies, comparisons): (Vec<_>, Vec<_>) = listed.into_iter().unzip();
    let path_of = |copy: &LeftCopy| copy.document().and_then(|document| document.path.clone());
    let files = copies.iter().zip(comparisons).map(|(copy, comparison)| path_of(copy).map(|path| FileOfCopy { path, comparison })).collect();
    let found = app.update(|look_app| look_at_files(files, look_app)).await;
    let mut offered = Vec::new();
    for (copy, file) in copies.iter().zip(found) {
        let FileOnDisk { state, destination } = file.unwrap_or(FileOnDisk { state: None, destination: None });
        if state == Some(CopyDiskState::SameAsCopy) {
            let id = copy.id();
            app.update(|remove_app| drop(work.read(remove_app).keeper().ask_left(move |held| held.remove(id))));
        } else {
            offered.push(OfferedCopy { destination, ..OfferedCopy::of(copy, state) });
        }
    }
    offered
}

impl FileOnDisk {
    /// Returns what is said of a file whose drive has not answered.
    fn unanswered() -> Self {
        Self { state: Some(CopyDiskState::Unreadable { reason: "its drive does not answer".to_owned() }), destination: None }
    }
}

/// Looks at `file`. This blocks for as long as its drive takes to answer.
fn look_at(file: &FileOfCopy) -> FileOnDisk {
    FileOnDisk { state: file.comparison.as_ref().map(FileComparison::disk_state), destination: Some(PathDestination::of(&file.path)) }
}
