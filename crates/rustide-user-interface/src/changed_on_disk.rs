//! Letting open documents follow files that changed on disk: [`follow_changed_files`] (specs/shell/changes-outside.md, OUTSIDE-020 to OUTSIDE-032 and
//! OUTSIDE-105, GITBASE-052, GITCHANGES-063; specs/shell/question-dialog.md, QUESTION-040 to QUESTION-043).

use std::{
    io, mem,
    path::{Path, PathBuf},
    sync::Arc,
};

use async_channel::Receiver;
use gpui::{App, AppContext as _, AsyncApp, Entity, Global, Task};
use rustide_commands::CommandOrigin;
use rustide_platform::is_same_path;
use rustide_text::TextVersion;
use rustide_workspace::FileFingerprint;

use crate::{
    CommandDispatcher, DocumentEntry, DocumentWell, DocumentWellEvent, FilesInChange, PreparedQuestion, Question, QuestionItem, QuestionService, StatusMessage,
    disk_state::DiskState,
    loading_from_disk::{DiskText, OtherVersion, load_from_disk, load_from_disk_replacing, opened, read_for},
    saving_before_closing::CHANGED_ON_DISK_KIND,
};

/// A document whose file changed on disk while it has unsaved edits, waiting to be asked which version to keep (OUTSIDE-021, QUESTION-041).
#[derive(Debug)]
struct ChangedFile {
    /// The document.
    document: DocumentEntry,
    /// The text that the file had on disk when it was read.
    disk_text: Arc<str>,
    /// The fingerprint of what the file held then, which the edits are kept over when the user says so.
    disk_fingerprint: FileFingerprint,
    /// The version of the document's text at which it was seen to differ from `disk_text`, or `None` when it was edited while the file was read.
    differing_version: Option<TextVersion>,
}

/// The files that wait for a quiet moment to be asked about, in one question (OUTSIDE-021, QUESTION-041).
#[derive(Debug, Default)]
struct ChangedOnDisk {
    /// The files that wait, in the order in which they were reported, each at most once.
    waiting: Vec<ChangedFile>,
}

impl Global for ChangedOnDisk {}

/// Lets the open documents follow the files at `paths`, which another program or a Git operation changed on disk (GITBASE-052).
///
/// A document without unsaved edits takes the new text as one step of its history called "Load from Disk", which Undo takes back (OUTSIDE-011 to
/// OUTSIDE-016). A document whose file is gone stays open with its text and counts as changed (OUTSIDE-030). A document with unsaved edits keeps them and is
/// asked which version to keep, in one question for all of them, at a quiet moment (OUTSIDE-020, OUTSIDE-021, QUESTION-040, QUESTION-041). Reading happens in
/// the background.
///
/// A document that a tab shows beside something else, as a comparison does, follows its file like one with a tab of its own (COMPARE-051). What shows a file
/// in yet another way hears of the change by [`DocumentWellEvent::ChangedOnDisk`].
pub fn follow_changed_files(documents: &Entity<DocumentWell>, paths: &[PathBuf], app: &mut App) {
    if !paths.is_empty() {
        documents.update(app, |_, context| context.emit(DocumentWellEvent::ChangedOnDisk(paths.to_vec())));
    }
    let mut found: Vec<DocumentEntry> = Vec::new();
    {
        let well = documents.read(app);
        let shown = well.documents().into_iter().filter_map(|entry| entry.document_shown(app));
        let beside: Vec<DocumentEntry> = shown.filter(|entry| well.find(entry.path()).is_none()).collect();
        for path in paths {
            for entry in well.find(path).into_iter().chain(beside.iter().filter(|entry| is_same_path(entry.path(), path))) {
                if !found.iter().any(|known| known.view().entity_id() == entry.view().entity_id()) {
                    found.push(entry.clone());
                }
            }
        }
    }
    if found.is_empty() {
        return;
    }
    let well = documents.clone();
    let (loading, read): (Vec<_>, Vec<_>) = found.into_iter().partition(|document| document.is_loading(app));
    // What a document that is being opened reads can be older than the change, so it is looked at when it is open. That can take long, so no other waits for
    // it.
    for documents_to_examine in loading.into_iter().map(|document| vec![document]).chain([read]) {
        let task_well = well.clone();
        app.spawn(async move |task_app| {
            let mut differing: Vec<ChangedFile> = Vec::new();
            for document in documents_to_examine {
                opened(&document, task_app).await;
                examine(&task_well, &document, &mut differing, task_app).await;
            }
            if !differing.is_empty() {
                task_app.update(|update_app| remember(&task_well, differing, update_app));
            }
        })
        .detach();
    }
}

/// Returns what is closed when the rename ends in which Rustide gives the file of `document` another name, if there is one.
fn rename_end(document: &DocumentEntry, app: &mut App) -> Option<Receiver<()>> {
    let destination = document.destination(app)?;
    FilesInChange::of(app).rename_end(&destination)
}

/// Examines `document`: applies the text on disk or marks the file missing, or adds the document to `differing` when it has unsaved edits that differ from
/// what is on disk.
async fn examine(documents: &Entity<DocumentWell>, document: &DocumentEntry, differing: &mut Vec<ChangedFile>, app: &mut AsyncApp) {
    // While Rustide gives the file another name there is none by the old one, and the document goes along.
    if let Some(end) = app.update(|read_app| rename_end(document, read_app)) {
        let _closed = end.recv().await;
    }
    let document = &app.update(|read_app| document.as_it_is_now(read_app));
    let Some(text) = app.update(|read_app| document.text_to_change(read_app)) else {
        app.update(|update_app| forget_waiting(document, update_app));
        return;
    };
    let version = text.snapshot().version();
    let path = document.path().to_path_buf();
    let detection = app.update(|read_app| document.encoding_detection(read_app));
    let read = app
        .background_spawn(async move {
            if is_missing(&path) {
                return None;
            }
            Some(read_for(&path, detection, text))
        })
        .await;
    let is_renamed = |read_app: &mut App| rename_end(document, read_app).is_some() || document.as_it_is_now(read_app).path() != document.path();
    match read {
        // The file got its other name while it was looked for by the old one.
        None if app.update(is_renamed) => Box::pin(examine(documents, document, differing, app)).await,
        None => {
            app.update(|update_app| forget_waiting(document, update_app));
            mark_missing(document, app);
            app.update(|read_app| {
                // A document that only a comparison shows is kept as changed by that, with another entry (COMPARE-107).
                if let Some(open) = documents.read(read_app).find(document.path()) {
                    open.set_disk_state(DiskState::Missing);
                }
            });
        }
        Some(Err(problem)) => report_unreadable(document, &problem, app),
        Some(Ok(DiskText { from_disk, contents, fingerprint })) => {
            // Edits that were typed while the file was read count too (OUTSIDE-026).
            let has_other_edits = !from_disk.change.is_empty() && app.update(|read_app| document.is_dirty(read_app));
            if has_other_edits && app.update(|read_app| document.disk_content(read_app)) == Some(fingerprint) {
                // The file holds what the edits were made on, so there is nothing to decide (OUTSIDE-004).
                app.update(|update_app| forget_waiting(document, update_app));
                document.set_disk_state(DiskState::Same);
            } else if has_other_edits {
                let current_version = app.update(|read_app| document.text_to_change(read_app).map(|current| current.snapshot().version()));
                let differing_version = (current_version == Some(version)).then_some(version);
                document.set_disk_state(DiskState::Differs);
                differing.push(ChangedFile { document: document.clone(), disk_text: contents, disk_fingerprint: fingerprint, differing_version });
            } else {
                app.update(|update_app| forget_waiting(document, update_app));
                differing.extend(load_and_report(document.clone(), app).await);
            }
        }
    }
}

/// Returns whether there is nothing at `path`. This reads the disk.
fn is_missing(path: &Path) -> bool {
    path.symlink_metadata().is_err_and(|error| matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory))
}

/// Marks `document` as changed because its file is gone, and says so in the status bar (OUTSIDE-030).
fn mark_missing(document: &DocumentEntry, app: &mut AsyncApp) {
    app.update(|update_app| {
        document.mark_file_missing(update_app);
        document.set_disk_state(DiskState::Missing);
        let message = format!("{} no longer exists on disk. Save it to write it again.", document.title(update_app));
        StatusMessage::set(update_app, message);
    });
}

/// Loads `document` from the disk, and says in the status bar when it cannot be shown (OUTSIDE-017). When the user typed meanwhile, the document keeps that,
/// and this returns what there is to ask about (OUTSIDE-026).
async fn load_and_report(document: DocumentEntry, app: &mut AsyncApp) -> Option<ChangedFile> {
    let loading = app.update(|update_app| load_from_disk(document.clone(), update_app));
    match loading.await {
        Ok(None) => {
            document.set_disk_state(DiskState::Same);
            None
        }
        Ok(Some(OtherVersion { contents, fingerprint })) => {
            document.set_disk_state(DiskState::Differs);
            Some(ChangedFile { document, disk_text: contents, disk_fingerprint: fingerprint, differing_version: None })
        }
        Err(problem) => {
            report_unreadable(&document, &problem, app);
            None
        }
    }
}

/// Leaves `document` as it is, whose file cannot be shown any more because of `problem`: its versions differ from then on, and the status bar says why
/// (OUTSIDE-017).
fn report_unreadable(document: &DocumentEntry, problem: &str, app: &mut AsyncApp) {
    document.set_disk_state(DiskState::Differs);
    app.update(|update_app| {
        let message = format!("{} could not be read from disk: {problem}", document.title(update_app));
        StatusMessage::set(update_app, message);
    });
}

/// Remembers the files in `differing` as waiting for the question, and makes the question wait for a quiet moment (OUTSIDE-021, QUESTION-041).
fn remember(documents: &Entity<DocumentWell>, differing: Vec<ChangedFile>, app: &mut App) {
    {
        let waiting = &mut app.default_global::<ChangedOnDisk>().waiting;
        for file in differing {
            let view = file.document.view().entity_id();
            match waiting.iter_mut().find(|known| known.document.view().entity_id() == view) {
                Some(known) => *known = file,
                None => waiting.push(file),
            }
        }
    }
    let well = documents.clone();
    let prepare = move |prepare_app: &mut App| prepare_question(&well, prepare_app);
    if let Err(error) = QuestionService::ask_when_quiet(app, CHANGED_ON_DISK_KIND, prepare) {
        tracing::warn!(%error, "the question about changed files could not be asked");
    }
}

/// Removes `document` from the files that wait, because there is nothing to ask about it any more (QUESTION-041).
fn forget_waiting(document: &DocumentEntry, app: &mut App) {
    let view = document.view().entity_id();
    app.default_global::<ChangedOnDisk>().waiting.retain(|file| file.document.view().entity_id() != view);
}

/// Returns the question about every file that still waits and still needs one, or `None` when nothing needs asking any more (QUESTION-040, QUESTION-041).
fn prepare_question(documents: &Entity<DocumentWell>, app: &mut App) -> Option<PreparedQuestion> {
    let waiting = mem::take(&mut app.default_global::<ChangedOnDisk>().waiting);
    let mut asking: Vec<ChangedFile> = Vec::with_capacity(waiting.len());
    let mut matched: Vec<DocumentEntry> = Vec::new();
    for file in waiting {
        if !is_still_open(documents, &file.document, app) || !file.document.is_dirty(app) {
            continue;
        }
        if still_differs(&file, app) {
            asking.push(file);
        } else {
            matched.push(file.document);
        }
    }
    for document in matched {
        let well = documents.clone();
        app.spawn(async move |task_app| {
            if let Some(differing) = load_and_report(document, task_app).await {
                task_app.update(|update_app| remember(&well, vec![differing], update_app));
            }
        })
        .detach();
    }
    if asking.is_empty() {
        return None;
    }
    let answered_documents: Vec<DocumentEntry> = asking.iter().map(|file| file.document.clone()).collect();
    let kept_versions = asking.iter().map(|file| (file.document.clone(), file.disk_fingerprint)).collect();
    let question = question_about(&asking, app);
    Some(PreparedQuestion::new(question, move |answer, answer_app| {
        if answer == "load" {
            load_replacing(answered_documents, answer_app).detach();
        } else {
            keep_edits(kept_versions, answer_app);
        }
    }))
}

/// Records that the edits are kept, so that saving writes over the versions with these fingerprints without asking again (OUTSIDE-023). When an agent answered,
/// it only closes the question, so the versions go on differing (OUTSIDE-023, OUTSIDE-102).
fn keep_edits(versions: Vec<(DocumentEntry, FileFingerprint)>, app: &mut App) {
    if !matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
        for (document, fingerprint) in versions {
            document.set_disk_content(fingerprint, app);
            document.set_disk_state(DiskState::Same);
        }
    }
}

/// Returns whether `document` is still open in `documents`.
fn is_still_open(documents: &Entity<DocumentWell>, document: &DocumentEntry, app: &App) -> bool {
    documents.read(app).find(document.path()).is_some_and(|open| open.view().entity_id() == document.view().entity_id())
}

/// Returns whether the document of `file` still has unsaved edits that differ from the text on disk that `file` remembered (QUESTION-041).
fn still_differs(file: &ChangedFile, app: &App) -> bool {
    let Some(current) = file.document.text_to_change(app) else { return false };
    let snapshot = current.snapshot();
    match file.differing_version {
        Some(version) if version == snapshot.version() => true,
        _ => !snapshot.has_text(&file.disk_text),
    }
}

/// Returns the question which version of `files` to keep, the one on disk or their unsaved edits (OUTSIDE-020).
fn question_about(files: &[ChangedFile], app: &App) -> Question {
    let items = files.iter().map(|file| item_for(&file.document, app)).collect();
    let text = if files.len() == 1 {
        "Another program changed this file, and you have unsaved edits in it. Which version do you want to keep?"
    } else {
        "Another program changed these files, and you have unsaved edits in them. Which versions do you want to keep?"
    };
    Question {
        kind: CHANGED_ON_DISK_KIND,
        origin: CommandOrigin::Rustide,
        title: "Files Changed on Disk".into(),
        text: text.into(),
        items,
        note: Some("If you load the files from disk, Undo brings your edits back as long as the files stay open.".into()),
        labels: vec![("load", "Load from Disk".into()), ("keep", "Keep My Edits".into())],
    }
}

/// Returns the item that lists `document` in a question.
pub(crate) fn item_for(document: &DocumentEntry, app: &App) -> QuestionItem {
    let item = QuestionItem::new(document.title(app)).with_path(document.path().to_path_buf());
    match document.path().parent() {
        Some(folder) => item.with_detail(folder.display().to_string()),
        None => item,
    }
}

/// Replaces the text of `documents` by what is on disk, as one step each that Undo takes back (OUTSIDE-024), on behalf of whoever gave the answer, also where
/// that happens later (MCPOPTIONS-055).
///
/// A document that is closed to an agent that answered stays as it is, with its unsaved edits and with its versions differing, so nothing is decided about it.
/// The status bar names each such file and says why, at once, so that the result of the agent's answer carries it (OUTSIDE-105).
///
/// The returned task ends when all are loaded, or with what the status bar says about those that are not: a file that is gone cannot be loaded, so its document
/// keeps the edits (OUTSIDE-024).
pub(crate) fn load_replacing(documents: Vec<DocumentEntry>, app: &mut App) -> Task<Result<(), String>> {
    let origin = CommandDispatcher::origin(app);
    let mut refusals: Vec<String> = Vec::new();
    let mut loadable: Vec<DocumentEntry> = Vec::with_capacity(documents.len());
    for document in documents {
        match document.check_access(app) {
            Ok(()) => loadable.push(document),
            Err(refusal) => refusals.push(format!("{} was not loaded from disk: {refusal}", document.path().display())),
        }
    }
    if !refusals.is_empty() {
        StatusMessage::set(app, refusals.join("; "));
    }
    app.spawn(async move |task_app| {
        let mut problems = refusals;
        for document in loadable {
            let start_loading = |origin_app: &mut App| load_from_disk_replacing(document.clone(), origin_app);
            let loading = task_app.update(|update_app| CommandDispatcher::run_for(update_app, origin, start_loading));
            let Err(problem) = loading.await else {
                document.set_disk_state(DiskState::Same);
                continue;
            };
            let path = document.path().to_path_buf();
            if task_app.background_spawn(async move { is_missing(&path) }).await {
                mark_missing(&document, task_app);
            } else {
                report_unreadable(&document, &problem, task_app);
            }
            problems.push(task_app.update(|read_app| StatusMessage::text(read_app).to_string()));
        }
        if problems.is_empty() { Ok(()) } else { Err(problems.join("; ")) }
    })
}
