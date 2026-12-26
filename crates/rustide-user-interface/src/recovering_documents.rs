//! Opening documents with the texts of copies that a crash has left behind: [`read_copies`] and [`recover_document`] (RECOVER-042).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use async_channel::Sender;
use gpui::{App, AppContext as _, AsyncApp, Entity, Task};
use rustide_workspace::{CopiedDocument, CopyDiskState, FileComparison, FileFingerprint, LeftCopyId, RecoveryError};

use crate::{
    DocumentEntry, DocumentFocus, DocumentWell, OpenedAs, RecoveredText, UnsavedWork,
    copies_on_disk::{FileOfCopy, FileOnDisk, look_at_files},
    disk_state::DiskState,
    document_commands::{activating, open_or_activate},
    document_editors::new_document_opener,
    loading_from_disk::change_into,
    offered_copy::OfferedCopy,
};

/// The folder below that of the copies which the identifiers of documents without a file name. It is never made, and closed to agents as all of that folder.
const NEW_DOCUMENTS: &str = "new";

/// What a name must not have so that it can be a part of an identifier.
const NO_FILE_NAME: [char; 9] = ['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

/// How many documents without a file were opened, so that two with the same name are two documents.
static NEW_COUNT: AtomicUsize = AtomicUsize::new(0);

/// Why nothing more is recovered.
const EXITING: &str = "Rustide is exiting";

/// Why a document does not get its text.
const CLOSED: &str = "it was closed";

/// A copy that was read to be put into its document.
#[derive(Debug)]
pub(crate) struct ReadCopy {
    /// The copy.
    id: LeftCopyId,
    /// What it is a copy of.
    document: CopiedDocument,
    /// Its text.
    text: String,
    /// How the file was when it was read, or `None` when there is none.
    disk_state: Option<CopyDiskState>,
}

/// What became of the old copy of a document that was recovered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OldCopy {
    /// It is gone, because there is a new one or nothing is unsaved any more.
    Removed,
    /// It is kept for some days, because the user wants no copies or has closed the document.
    Declined,
    /// It is as it was, because there is no new one yet.
    Kept,
}

/// The text of a copy with what its file is compared with, or why it cannot be read.
type CopyText = Result<(String, Option<FileComparison>), RecoveryError>;

/// Reads `copies`, which the keeper of `work` holds, and how their files are. Of each it returns why that did not work, if it did not.
pub(crate) async fn read_copies(copies: &[OfferedCopy], work: &Entity<UnsavedWork>, app: &mut AsyncApp) -> Vec<Result<ReadCopy, String>> {
    let ids: Vec<LeftCopyId> = copies.iter().map(|copy| copy.id).collect();
    let reading = app.update(|read_app| work.read(read_app).keeper().ask_left(move |held| ids.into_iter().map(|id| held.read(id)).collect::<Vec<_>>()));
    let Ok(read) = reading.await else { return copies.iter().map(|_| Err(EXITING.to_owned())).collect() };
    let comparison_of = |result: &CopyText| result.as_ref().ok().and_then(|(_, comparison)| comparison.clone());
    let files =
        copies.iter().zip(&read).map(|(copy, result)| copy.path().map(|path| FileOfCopy { path: path.to_path_buf(), comparison: comparison_of(result) }));
    let looking = app.update(|look_app| look_at_files(files.collect(), look_app));
    let found = looking.await;
    copies.iter().zip(read).zip(found).map(|((copy, result), file)| put_together(copy, result, file)).collect()
}

/// Returns `copy` with its text from `result`, and with how its file is, as `file` says.
///
/// # Errors
///
/// Returns why there is no text, or nobody knows of which document.
fn put_together(copy: &OfferedCopy, result: CopyText, file: Option<FileOnDisk>) -> Result<ReadCopy, String> {
    let (text, _) = result.map_err(|error| error.to_string())?;
    let document = copy.document.clone().ok_or("nobody can read which document it is")?;
    Ok(ReadCopy { id: copy.id, document, text, disk_state: file.and_then(|on_disk| on_disk.state) })
}

/// Opens the document of `copy` in `documents` at once, and puts the text of the copy in place as an unsaved change when the file was read. The old copy goes
/// only when the keeper of `work` has a new one, or when nothing is unsaved any more.
///
/// The returned task ends with what became of the old copy, or with why the document could not get its text. The copy is still there then.
pub(crate) fn recover_document(copy: ReadCopy, documents: &Entity<DocumentWell>, work: &Entity<UnsavedWork>, app: &mut App) -> Task<Result<OldCopy, String>> {
    let entry = match open(&copy.document, documents, app) {
        Ok(entry) => entry,
        Err(reason) => return Task::ready(Err(reason)),
    };
    if copy.disk_state == Some(CopyDiskState::SameAsCopy) {
        let id = copy.id;
        drop(work.read(app).keeper().ask_left(move |held| held.remove(id)));
        return Task::ready(Ok(OldCopy::Removed));
    }
    let (well, unsaved_work) = (documents.clone(), work.clone());
    app.spawn(async move |task_app| put_back(copy, &entry, &well, &unsaved_work, task_app).await)
}

/// Puts the text of `copy` into `entry` once its file was read, and lets the keeper of `work` make a new copy.
///
/// # Errors
///
/// Returns why the document could not get its text, also when it is closed before.
async fn put_back(
    copy: ReadCopy,
    entry: &DocumentEntry,
    documents: &Entity<DocumentWell>,
    work: &Entity<UnsavedWork>,
    app: &mut AsyncApp,
) -> Result<OldCopy, String> {
    let ReadCopy { id, document, text, disk_state } = copy;
    read_while_open(entry, documents, app).await?;
    let base = document.base.unwrap_or_else(|| FileFingerprint::of(text.as_bytes()));
    put_text(entry, Arc::from(text), &document, app).await?;
    if let Some(compared) = disk_state {
        app.update(|state_app| set_base(entry, base, &compared, state_app));
    }
    let view = entry.view().entity_id();
    let (is_keeping, copying) = app.update(|copy_app| work.update(copy_app, |service, context| (service.is_keeping(), service.copy(view, context))));
    let is_copied = copying.await;
    Ok(app.update(|end_app| {
        let keeper = work.read(end_app).keeper();
        if is_copied {
            drop(keeper.ask_left(move |held| held.remove(id)));
            OldCopy::Removed
        } else if !is_keeping || !is_open(entry, documents, end_app) {
            // The user wants no copies, or has decided against the recovered changes when closing the document, so this one stays only for some days.
            drop(keeper.ask_left(move |held| held.decline(id)));
            OldCopy::Declined
        } else {
            OldCopy::Kept
        }
    }))
}

/// Waits until the file of `entry` was read.
///
/// # Errors
///
/// Returns that the document is not open in `documents` any more.
async fn read_while_open(entry: &DocumentEntry, documents: &Entity<DocumentWell>, app: &mut AsyncApp) -> Result<(), String> {
    let (sender, changes) = async_channel::unbounded();
    let closing = sender.clone();
    let tell = |channel: &Sender<()>| {
        if channel.try_send(()).is_err() {
            tracing::debug!("a document changed after it was recovered");
        }
    };
    let _subscriptions = app.update(|observer_app| {
        (entry.observe(observer_app, Rc::new(move |_: &mut App| tell(&sender))), observer_app.observe(documents, move |_, _| tell(&closing)))
    });
    loop {
        let (is_there, is_loading) = app.update(|read_app| (is_open(entry, documents, read_app), entry.is_loading(read_app)));
        if !is_there {
            return Err(CLOSED.to_owned());
        }
        if !is_loading {
            return Ok(());
        }
        changes.recv().await.map_err(|_| EXITING.to_owned())?;
    }
}

/// Returns whether `entry` is open in `documents`.
fn is_open(entry: &DocumentEntry, documents: &Entity<DocumentWell>, app: &App) -> bool {
    let view = entry.view().entity_id();
    documents.read(app).documents().into_iter().any(|open| open.view().entity_id() == view)
}

/// Makes `base`, which the recovered changes were made to, what saving compares the file of `entry` with, so that it asks when the file holds something else
/// (OUTSIDE-040). `compared` says how the file was before it was opened; it can have changed until the editor read it, which counts too.
fn set_base(entry: &DocumentEntry, base: FileFingerprint, compared: &CopyDiskState, app: &mut App) {
    let is_read_differently = entry.unsaved_text(app).and_then(|unsaved| unsaved.disk_content).is_some_and(|read| read != base);
    entry.set_disk_content(base, app);
    if is_read_differently || !matches!(compared, CopyDiskState::Unchanged | CopyDiskState::Missing) {
        entry.set_disk_state(DiskState::Differs);
    } else if *compared == CopyDiskState::Missing {
        entry.set_disk_state(DiskState::Missing);
    }
}

/// Opens `document`, or goes to it when its file is open already, and returns it.
///
/// # Errors
///
/// Returns why it cannot be opened.
fn open(document: &CopiedDocument, documents: &Entity<DocumentWell>, app: &mut App) -> Result<DocumentEntry, String> {
    let Some(path) = document.path.clone() else { return open_new(&document.name, documents, app) };
    activating(app, |open_app| open_or_activate(documents, path.clone(), OpenedAs::Ordinary, DocumentFocus::Moves, open_app))?;
    documents.read(app).find(&path).cloned().ok_or_else(|| CLOSED.to_owned())
}

/// Opens a new document called `name`, which has no file.
///
/// # Errors
///
/// Returns that no editor opens such documents.
fn open_new(name: &str, documents: &Entity<DocumentWell>, app: &mut App) -> Result<DocumentEntry, String> {
    let opener = new_document_opener(app).ok_or("no editor opens documents without a file")?;
    let folder = crate::SolutionState::key_folder(app).ok_or("no folder for what belongs to this computer is known")?;
    let entry = opener(new_identifier(rustide_workspace::RecoveryStore::new(&folder).folder(), name), name.to_owned().into(), app);
    let opened_entry = entry.clone();
    activating(app, |open_app| {
        documents.update(open_app, |well, context| well.open(entry, context));
        Ok(())
    })?;
    Ok(opened_entry)
}

/// Returns an identifier below `folder` that no other document has, for one called `name`.
fn new_identifier(folder: &Path, name: &str) -> PathBuf {
    let number = NEW_COUNT.fetch_add(1, Ordering::Relaxed);
    let is_allowed = |letter: char| !letter.is_control() && !NO_FILE_NAME.contains(&letter);
    let file_name: String = name.chars().map(|letter| if is_allowed(letter) { letter } else { '_' }).collect();
    // A name of dots alone would lead somewhere else.
    let is_plain = file_name.chars().any(|letter| letter != '.' && letter != ' ');
    folder.join(NEW_DOCUMENTS).join(number.to_string()).join(if is_plain { file_name.as_str() } else { "document" })
}

/// Puts `text` in place in `entry` as an unsaved change, written like `document` was. When the document changes meanwhile, it is worked out again.
///
/// # Errors
///
/// Returns why the document does not take it.
async fn put_text(entry: &DocumentEntry, text: Arc<str>, document: &CopiedDocument, app: &mut AsyncApp) -> Result<(), String> {
    loop {
        let change = match app.update(|read_app| entry.text_to_change(read_app)) {
            None => None,
            Some(before) => {
                let wanted = Arc::clone(&text);
                Some(app.background_spawn(async move { change_into(before, &wanted) }).await?.change)
            }
        };
        let put = app.update(|put_app| {
            let fits = change.as_ref().is_none_or(|prepared| entry.takes_change(prepared, put_app));
            let recovered = RecoveredText { text: Arc::clone(&text), change, encoding: document.encoding, line_ending: document.line_ending };
            fits.then(|| entry.recover_text(recovered, put_app))
        });
        if let Some(result) = put {
            return result;
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/recovering_documents.rs"]
mod tests;
