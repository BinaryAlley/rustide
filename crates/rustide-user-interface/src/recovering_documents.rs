//! Opening a document with the text of a copy that a crash has left behind: [`recover_document`] (RECOVER-042).

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use gpui::{App, AppContext as _, AsyncApp, Entity};
use rustide_workspace::{CopiedDocument, CopyDiskState, FileFingerprint};

use crate::{
    DocumentEntry, DocumentFocus, DocumentWell, RecoveredText, UnsavedWork,
    disk_state::DiskState,
    document_commands::{activating, open_or_activate},
    document_editors::new_document_opener,
    loading_from_disk::{change_into, opened},
    offered_copy::OfferedCopy,
};

/// The folder below that of the copies which the identifiers of documents without a file name. It is never made, and closed to agents as all of that folder.
const NEW_DOCUMENTS: &str = "new";

/// What a name must not have so that it can be a part of an identifier.
const NO_FILE_NAME: [char; 9] = ['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

/// How many documents without a file were opened, so that two with the same name are two documents.
static NEW_COUNT: AtomicUsize = AtomicUsize::new(0);

/// Opens the document of `copy`, which the keeper of `work` holds, in `documents` and puts the text of the copy in place as an unsaved change. The old copy
/// goes only when there is a new one, or when nothing is unsaved any more.
///
/// # Errors
///
/// Returns why the document could not get its text. The copy is still there then.
pub(crate) async fn recover_document(
    copy: OfferedCopy,
    documents: &Entity<DocumentWell>,
    work: &Entity<UnsavedWork>,
    app: &mut AsyncApp,
) -> Result<(), String> {
    let id = copy.id;
    let document = copy.document.ok_or("nobody can read which document it is")?;
    let reading = app.update(|read_app| work.read(read_app).keeper().ask(move |copies| copies.read_left(id)));
    let (text, disk_state) = reading.await.map_err(|_| "Rustide is exiting".to_owned())?.map_err(|error| error.to_string())?;
    let entry = app.update(|open_app| open(&document, documents, open_app))?;
    if disk_state == Some(CopyDiskState::SameAsCopy) {
        app.update(|remove_app| drop(work.read(remove_app).keeper().ask(move |copies| copies.remove_left(id))));
        return Ok(());
    }
    opened(&entry, app).await;
    let base = document.base.unwrap_or_else(|| FileFingerprint::of(text.as_bytes()));
    put_text(&entry, Arc::from(text), &document, app).await?;
    if let Some(compared) = disk_state {
        app.update(|state_app| set_base(&entry, base, &compared, state_app));
    }
    let view = entry.view().entity_id();
    let (is_keeping, copying) = app.update(|copy_app| work.update(copy_app, |service, context| (service.is_keeping(), service.copy(view, context))));
    let is_copied = copying.await;
    app.update(|remove_app| {
        let keeper = work.read(remove_app).keeper();
        if is_copied {
            drop(keeper.ask(move |copies| copies.remove_left(id)));
        } else if !is_keeping {
            // The user wants no copies, so this one stays only for some days.
            drop(keeper.ask(move |copies| copies.decline_left(id)));
        }
    });
    Ok(())
}

/// Makes `base`, which the recovered changes were made to, what saving compares the file of `entry` with, so that it asks when the file holds something else
/// (OUTSIDE-040). `compared` says how the file was before it was opened; it can have changed until the editor read it, which counts too.
fn set_base(entry: &DocumentEntry, base: FileFingerprint, compared: &CopyDiskState, app: &mut App) {
    let is_read_differently = entry.unsaved_text(app).and_then(|unsaved| unsaved.disk_content).is_some_and(|read| read != base);
    entry.set_disk_content(base, app);
    match compared {
        CopyDiskState::Unchanged if !is_read_differently => {}
        CopyDiskState::Missing if !is_read_differently => entry.set_disk_state(DiskState::Missing),
        _ => entry.set_disk_state(DiskState::Differs),
    }
}

/// Opens `document`, or goes to it when its file is open already, and returns it.
///
/// # Errors
///
/// Returns why it cannot be opened.
fn open(document: &CopiedDocument, documents: &Entity<DocumentWell>, app: &mut App) -> Result<DocumentEntry, String> {
    let Some(path) = document.path.clone() else { return open_new(&document.name, documents, app) };
    activating(app, |open_app| open_or_activate(documents, path.clone(), DocumentFocus::Moves, open_app))?;
    documents.read(app).find(&path).cloned().ok_or_else(|| "it was closed".to_owned())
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
