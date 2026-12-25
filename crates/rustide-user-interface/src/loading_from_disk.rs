//! Putting the text that a file has on the disk into the open document of that file: [`load_from_disk`].

use std::{path::Path, rc::Rc, sync::Arc};

use gpui::{App, AppContext as _, AsyncApp, Task};
use rustide_editor::{PreparedChange, TextToChange};
use rustide_platform::PathDestination;
use rustide_text::{EncodingDetection, LineComparison, LineIndex, TextSnapshot, edits_between};
use rustide_workspace::{FileFingerprint, TextFile};

use crate::{CommandDispatcher, DocumentEntry, FilesInChange, TextFromDisk};

/// A file as it was read from the disk for a document: the change that makes the document's text that of the file, and the text of the file.
pub(crate) struct DiskText {
    /// What makes the document's text into that of the disk. It is empty when both are equal.
    pub(crate) from_disk: TextFromDisk,
    /// The text that the file holds, with its line breaks as they are on the disk.
    pub(crate) contents: Arc<str>,
    /// The fingerprint of the content of the file.
    pub(crate) fingerprint: FileFingerprint,
}

/// How a text becomes another one.
pub(crate) struct LineChange {
    /// What makes the one into the other.
    pub(crate) change: PreparedChange,
    /// Where each line of the first text is in the second one, if it is still there.
    kept_lines: Arc<[Option<LineIndex>]>,
}

/// What is to be done with a document whose file was read.
enum LoadingStep {
    /// The text of the disk was put in place, or there is nothing to do.
    Done,
    /// The document keeps its unsaved edits, and what the file holds is another version.
    Kept(OtherVersion),
    /// The document was edited or changed in another way meanwhile, so the text has to be compared again.
    Again,
}

/// What the file of a document holds that keeps its unsaved edits.
#[derive(Debug)]
pub(crate) struct OtherVersion {
    /// The text of the file, with its line breaks as they are on the disk.
    pub(crate) contents: Arc<str>,
    /// The fingerprint of the content of the file.
    pub(crate) fingerprint: FileFingerprint,
}

/// Whether unsaved edits keep the document's text when its file changes on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnsavedEdits {
    /// The document keeps its edits (OUTSIDE-022).
    Keep,
    /// The text of the disk replaces the edits as one step that Undo takes back (OUTSIDE-024).
    Replace,
}

/// Puts the text that the file of `document` has on the disk into it, if it has no unsaved edits. Only what differs is replaced, as one step of the document's
/// history called "Load from Disk", with the encoding and the line breaks of the file, and the document counts as saved then. It does not take the focus, and
/// it is no jump (specs/shell/changes-outside.md, OUTSIDE-011 to OUTSIDE-016).
///
/// A document with unsaved edits keeps them, also those typed while the file is read (OUTSIDE-026), unless its text is the one of the disk: then it counts as
/// saved (OUTSIDE-025). A document that is just being opened is loaded first.
///
/// The returned task ends when that is done, with what the file holds when the document keeps its edits, or with why the file could not be read or shown. The
/// document is as it was then.
///
/// The text is put in place later than this returns, and still on behalf of whoever wanted it when this was called ([`CommandDispatcher::origin`]). When the
/// document is closed to that one then, it stays as it is, and the task ends with the sentence that says why (MCPOPTIONS-055, OUTSIDE-105).
pub(crate) fn load_from_disk(document: DocumentEntry, app: &mut App) -> Task<Result<Option<OtherVersion>, String>> {
    load(document, UnsavedEdits::Keep, app)
}

/// Puts the text that the file of `document` has on the disk into it as one step of its history called "Load from Disk", replacing unsaved edits too, which
/// Undo takes back (OUTSIDE-024). The document counts as saved afterwards. It is done on behalf of whoever wanted it when this was called, as
/// [`load_from_disk`] says.
pub(crate) fn load_from_disk_replacing(document: DocumentEntry, app: &mut App) -> Task<Result<(), String>> {
    let loading = load(document, UnsavedEdits::Replace, app);
    app.spawn(async move |_| loading.await.map(drop))
}

/// Loads the disk's text into `document`, with what `unsaved` says about unsaved edits, on behalf of whoever wants it now.
fn load(document: DocumentEntry, unsaved: UnsavedEdits, app: &mut App) -> Task<Result<Option<OtherVersion>, String>> {
    // The task below knows nothing of it any more, and what it does would count as done by Rustide, which may change every document.
    let origin = CommandDispatcher::origin(app);
    app.spawn(async move |task_app| {
        opened(&document, task_app).await;
        loop {
            let Some(text) = task_app.update(|read_app| document.text_to_change(read_app)) else { return Ok(None) };
            let path = document.path().to_path_buf();
            let (files, detection) = task_app.update(|read_app| (FilesInChange::of(read_app), document.encoding_detection(read_app)));
            let read = task_app.background_spawn(async move {
                files.settled(&PathDestination::of(&path)).await;
                read_for(&path, detection, text)
            });
            let read = read.await?;
            let take_text = |origin_app: &mut App| take(&document, read, unsaved, origin_app);
            match task_app.update(|update_app| CommandDispatcher::run_for(update_app, origin, take_text))? {
                LoadingStep::Done => return Ok(None),
                LoadingStep::Kept(version) => return Ok(Some(version)),
                LoadingStep::Again => {}
            }
        }
    })
}

/// Waits until `document` is open.
pub(crate) async fn opened(document: &DocumentEntry, app: &mut AsyncApp) {
    let (sender, receiver) = async_channel::unbounded();
    let tell = Rc::new(move |_: &mut App| {
        if sender.try_send(()).is_err() {
            tracing::debug!("a document changed after its text was loaded");
        }
    });
    let _subscription = app.update(|observer_app| document.observe(observer_app, tell));
    while app.update(|read_app| document.is_loading(read_app)) {
        if receiver.recv().await.is_err() {
            return;
        }
    }
}

/// Reads the file at `path`, whose encoding `detection` finds, and works out how the document's `text` becomes that of the file, with the text of the file.
/// This takes time.
///
/// # Errors
///
/// Returns why the file cannot be read.
pub(crate) fn read_for(path: &Path, detection: EncodingDetection, text: TextToChange) -> Result<DiskText, String> {
    let (file, fingerprint) = TextFile::read_marked(path, detection).map_err(|error| error.to_string())?;
    let LineChange { change, kept_lines } = change_into(text, &file.text)?;
    let from_disk = TextFromDisk { change, encoding: file.encoding, line_ending: file.line_ending, kept_lines };
    Ok(DiskText { from_disk, contents: Arc::from(file.text), fingerprint })
}

/// Works out how `text` of a document becomes `wanted`, in which only the lines that differ change, and where each of its lines is then, if it is still there.
/// This takes time.
///
/// # Errors
///
/// Returns why the change cannot be made.
pub(crate) fn change_into(text: TextToChange, wanted: &str) -> Result<LineChange, String> {
    let before = text.snapshot().clone();
    let after = TextSnapshot::new(wanted, before.version());
    let comparison = LineComparison::new(&before, &after);
    let mut kept_lines = vec![None; before.line_count()];
    for row in comparison.rows().iter().filter(|row| row.is_equal) {
        if let Some(line) = row.left.map(LineIndex::get).and_then(|index| kept_lines.get_mut(index)) {
            *line = row.right;
        }
    }
    let change = text.change(edits_between(&before, &after, &comparison)).map_err(|error| error.to_string())?;
    Ok(LineChange { change, kept_lines: Arc::from(kept_lines) })
}

/// Puts `text` into `document` if it still fits and takes no edits away.
///
/// # Errors
///
/// Returns why the document does not take it, also when it is closed to whoever this is done for ([`DocumentEntry::check_access`]).
fn take(document: &DocumentEntry, text: DiskText, unsaved: UnsavedEdits, app: &mut App) -> Result<LoadingStep, String> {
    let DiskText { from_disk, contents, fingerprint } = text;
    if !document.takes_change(&from_disk.change, app) {
        return Ok(LoadingStep::Again);
    }
    if unsaved == UnsavedEdits::Replace || !document.is_dirty(app) || from_disk.change.is_empty() {
        document.take_from_disk(from_disk, app)?;
        document.set_disk_content(fingerprint, app);
        return Ok(LoadingStep::Done);
    }
    Ok(LoadingStep::Kept(OtherVersion { contents, fingerprint }))
}
