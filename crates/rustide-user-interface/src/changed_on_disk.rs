//! Letting open documents follow files that changed on disk: [`follow_changed_files`] (specs/shell/changes-outside.md, OUTSIDE-010 to OUTSIDE-030,
//! GITBASE-052, GITCHANGES-063).

use std::{io, path::PathBuf};

use gpui::{App, AppContext as _, AsyncApp, Entity};
use rustide_commands::CommandOrigin;

use crate::{
    DocumentEntry, DocumentWell, Question, QuestionItem, QuestionService, StatusMessage,
    loading_from_disk::{load_from_disk, load_from_disk_replacing, read_for},
    saving_before_closing::CHANGED_ON_DISK_KIND,
};

/// Lets the open documents follow the files at `paths`, which another program or a Git operation changed on disk (GITBASE-052).
///
/// A document without unsaved edits takes the new text as one step of its history called "Load from Disk", which Undo takes back (OUTSIDE-011 to OUTSIDE-016).
/// A document whose file is gone stays open with its text and counts as changed (OUTSIDE-030). A document with unsaved edits keeps them and is asked which
/// version to keep, in one question for all of them (OUTSIDE-020). Reading happens in the background.
pub fn follow_changed_files(documents: &Entity<DocumentWell>, paths: &[PathBuf], app: &mut App) {
    let mut found: Vec<DocumentEntry> = Vec::new();
    {
        let well = documents.read(app);
        for path in paths {
            if let Some(entry) = well.find(path).filter(|entry| !found.iter().any(|known| known.path() == entry.path())) {
                found.push(entry.clone());
            }
        }
    }
    if found.is_empty() {
        return;
    }
    app.spawn(async move |task_app| {
        let mut differing: Vec<DocumentEntry> = Vec::new();
        for document in found {
            examine(&document, &mut differing, task_app).await;
        }
        if !differing.is_empty() {
            ask_which_version(&differing, task_app);
        }
    })
    .detach();
}

/// Examines `document`: applies the text on disk or marks the file missing, or adds the document to `differing` when it has unsaved edits that differ from
/// what is on disk.
async fn examine(document: &DocumentEntry, differing: &mut Vec<DocumentEntry>, app: &mut AsyncApp) {
    let Some(text) = app.update(|read_app| document.text_to_change(read_app)) else { return };
    let path = document.path().to_path_buf();
    let is_dirty = app.update(|read_app| document.is_dirty(read_app));
    let read = app
        .background_spawn(async move {
            let is_missing = path.symlink_metadata().is_err_and(|error| matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory));
            if is_missing {
                return None;
            }
            Some(read_for(&path, text))
        })
        .await;
    match read {
        None => mark_missing(document, app),
        Some(Err(problem)) => {
            let message = app.update(|read_app| format!("{} could not be read from disk: {problem}", document.title(read_app)));
            app.update(|status_app| StatusMessage::set(status_app, message));
        }
        Some(Ok(disk)) if !is_dirty || disk.change.is_empty() => load_and_report(document.clone(), app).await,
        Some(Ok(_)) => {
            if app.update(|read_app| document.is_dirty(read_app)) {
                differing.push(document.clone());
            } else {
                load_and_report(document.clone(), app).await;
            }
        }
    }
}

/// Marks `document` as changed because its file is gone, and says so in the status bar (OUTSIDE-030).
fn mark_missing(document: &DocumentEntry, app: &mut AsyncApp) {
    app.update(|update_app| {
        document.mark_file_missing(update_app);
        let message = format!("{} no longer exists on disk. Save it to write it again.", document.title(update_app));
        StatusMessage::set(update_app, message);
    });
}

/// Loads `document` from the disk, and says in the status bar when it cannot be shown (OUTSIDE-017).
async fn load_and_report(document: DocumentEntry, app: &mut AsyncApp) {
    let loading = app.update(|update_app| load_from_disk(document.clone(), update_app));
    if let Err(problem) = loading.await {
        let message = app.update(|read_app| format!("{} could not be read from disk: {problem}", document.title(read_app)));
        app.update(|status_app| StatusMessage::set(status_app, message));
    }
}

/// Asks which version of `documents` to keep, the one on disk or their unsaved edits (OUTSIDE-020), and loads the disk's versions when that is the answer.
fn ask_which_version(documents: &[DocumentEntry], task_app: &mut AsyncApp) {
    let listed = task_app.update(|ask_app| {
        let items: Vec<QuestionItem> = documents
            .iter()
            .map(|document| {
                let item = QuestionItem::new(document.title(ask_app)).with_path(document.path().to_path_buf());
                match document.path().parent() {
                    Some(folder) => item.with_detail(folder.display().to_string()),
                    None => item,
                }
            })
            .collect();
        let text = if documents.len() == 1 {
            "Another program changed this file, and you have unsaved edits in it. Which version do you want to keep?"
        } else {
            "Another program changed these files, and you have unsaved edits in them. Which versions do you want to keep?"
        };
        let answered_documents = documents.to_vec();
        let question = Question {
            kind: CHANGED_ON_DISK_KIND,
            origin: CommandOrigin::Rustide,
            title: "Files Changed on Disk".into(),
            text: text.into(),
            items,
            note: Some("If you load the files from disk, Undo brings your edits back as long as the files stay open.".into()),
            labels: vec![("load", "Load from Disk".into()), ("keep", "Keep My Edits".into())],
        };
        QuestionService::ask(ask_app, question, move |answer, answer_app| {
            if answer == "load" {
                load_replacing(answered_documents, answer_app);
            }
        })
        .map(drop)
    });
    if let Err(error) = listed {
        tracing::warn!(%error, "the question about changed files could not be asked");
    }
}

/// Replaces the text of `documents` by what is on disk, as one step each that Undo takes back (OUTSIDE-024).
fn load_replacing(documents: Vec<DocumentEntry>, app: &mut App) {
    app.spawn(async move |task_app| {
        for document in documents {
            let loading = task_app.update(|update_app| load_from_disk_replacing(document.clone(), update_app));
            if let Err(problem) = loading.await {
                let message = task_app.update(|read_app| format!("{} could not be read from disk: {problem}", document.title(read_app)));
                task_app.update(|status_app| StatusMessage::set(status_app, message));
            }
        }
    })
    .detach();
}
