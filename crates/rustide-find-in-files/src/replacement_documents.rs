//! The end of a replacement: the open documents are changed in their editors, all in one moment (FINDFILES-052).

use std::{collections::HashMap, mem, sync::Arc};

use gpui::{App, AppContext as _, AsyncApp, SharedString, WeakEntity};
use regex::Regex;
use rustide_commands::CommandOrigin;
use rustide_editor::{PreparedChange, TextToChange};
use rustide_text_search::{PatternReplacement, SearchedParts};
use rustide_user_interface::{
    ChangedFile, CommandDispatcher, DocumentEntry, FileHold, FilesInChange, GlobalActions, LanguageHost, OpenFiles, drop_in_background,
};

use crate::{
    FindInFiles,
    replaced_text::ReplacedText,
    replacement::LOADING_DELAY,
    replacement_worker::{FileToReplace, ReplacementWork},
    searched_file::SearchedFile,
    searched_text_part::SearchedTextPart,
};

/// How often the new texts are worked out again because documents were edited meanwhile, before those documents are left as they are.
const MAXIMUM_ATTEMPT_COUNT: usize = 100;

/// What replaces in the open documents.
#[derive(Debug)]
pub(crate) struct DocumentsToReplace {
    /// Find in Files, which counts the edits.
    pub(crate) service: WeakEntity<FindInFiles>,
    /// What the threads of the replacement share.
    pub(crate) work: Arc<ReplacementWork>,
    /// What is looked for and what takes its place.
    pub(crate) texts: Arc<(Regex, PatternReplacement)>,
    /// The part of the document in which matches are replaced, unless that is all of it.
    pub(crate) part: Option<SearchedTextPart>,
    /// Who wants it.
    pub(crate) origin: CommandOrigin,
    /// What the action is called.
    pub(crate) description: SharedString,
}

/// The new text of a document, or why there is none, worked out for one state of it.
#[derive(Debug)]
struct NewDocument {
    /// What is put in place in it. Without a match, or a new text, it changes nothing and is only there to tell whether the document is the same.
    change: PreparedChange,
    /// What becomes of the text.
    replaced: Result<ReplacedText, String>,
}

/// A document for which a new text has to be worked out.
#[derive(Debug)]
struct DocumentToReplace {
    /// The position of its file.
    position: usize,
    /// The document as it is now.
    document: TextToChange,
    /// Where in this text matches are replaced, unless that is everywhere.
    parts: Option<SearchedParts>,
}

/// The new texts that are there already, by the positions of their files.
type NewDocuments = HashMap<usize, NewDocument>;

/// What has to be done before the documents can be changed.
#[derive(Debug)]
enum NextTask {
    /// Nothing: all is done.
    Nothing,
    /// Waiting for a document that loads, or for a file that somebody else changes.
    Wait,
    /// Replacing in these files, which were closed meanwhile and that no editor reads now.
    ReplaceClosed(Vec<(FileToReplace, FileHold)>),
    /// Working out the new texts of these documents.
    WorkOut(Vec<DocumentToReplace>),
}

impl DocumentsToReplace {
    /// Replaces in `files`, which were open when somebody looked, and makes everything that the replacement has changed one action. When the replacement is
    /// stopped before the documents are changed, they are left as they are.
    pub(crate) async fn replace(&self, mut files: Vec<FileToReplace>, task_app: &mut AsyncApp) {
        let mut new_documents = NewDocuments::new();
        let mut attempt_count = 0_usize;
        loop {
            let is_last = attempt_count >= MAXIMUM_ATTEMPT_COUNT;
            let (work, texts) = (Arc::clone(&self.work), Arc::clone(&self.texts));
            match task_app.update(|app| self.go_on(&mut files, &mut new_documents, is_last, app)) {
                NextTask::Nothing => {
                    // What is left of a replacement that was stopped is large, so it is not freed on this thread.
                    task_app.background_spawn(async move { drop(new_documents) }).detach();
                    return;
                }
                NextTask::Wait => task_app.background_executor().timer(LOADING_DELAY).await,
                NextTask::ReplaceClosed(closed) => {
                    let replacing = async move {
                        for (file, hold) in closed {
                            work.replace_held(&file, &texts, hold);
                        }
                    };
                    task_app.background_spawn(replacing).await;
                }
                NextTask::WorkOut(missing) => {
                    attempt_count = attempt_count.saturating_add(1);
                    let working = async move { missing.into_iter().map_while(|document| work_out(&work, &texts, document)).collect::<Vec<_>>() };
                    new_documents.extend(task_app.background_spawn(working).await);
                }
            }
        }
    }

    /// Changes the documents of `files` if all of their new texts are there, and otherwise returns what has to be done before. Those that are never ready
    /// because they are edited all the time are left as they are when this `is_last`.
    fn go_on(&self, files: &mut Vec<FileToReplace>, new_documents: &mut NewDocuments, is_last: bool, app: &mut App) -> NextTask {
        if self.work.shared.is_stopped() {
            self.finish(Vec::new(), app);
            return NextTask::Nothing;
        }
        let open_files = OpenFiles::now(app);
        let is_loading = |file: &FileToReplace| open_files.of_file(file.real_path()).is_some_and(|entry| entry.is_loading(app));
        if open_files.has_unknown() || files.iter().any(is_loading) {
            return NextTask::Wait;
        }
        let closed: Vec<FileToReplace> = files.extract_if(.., |file| open_files.of_file(file.real_path()).is_none()).collect();
        if self.work.may_write_closed_files && !closed.is_empty() {
            return hold(closed, files, app);
        }
        for file in closed {
            self.work.add(file.position, file.unwritten("It was closed before it could be changed."));
        }
        let has_no_text = |file: &mut FileToReplace| open_files.of_file(file.real_path()).is_none_or(|entry| entry.text_to_change(app).is_none());
        for file in files.extract_if(.., has_no_text) {
            self.work.add(file.position, file.unwritten("Its editor has no text."));
        }
        let mut missing = Vec::new();
        let mut ready = Vec::new();
        for file in files.iter() {
            let Some((entry, text)) = open_files.of_file(file.real_path()).and_then(|entry| Some((entry, entry.text_to_change(app)?))) else { continue };
            match new_documents.get(&file.position) {
                Some(known) if entry.takes_change(&known.change, app) => ready.push((file.clone(), entry.clone())),
                _ if is_last => self.work.add(file.position, file.unwritten("It was edited all the time.")),
                _ => match self.part.as_ref().map(|part| part.parts_now(app)).transpose() {
                    Ok(part) => missing.push(DocumentToReplace { position: file.position, document: text, parts: part.flatten() }),
                    Err(reason) => self.work.add(file.position, file.unwritten(reason)),
                },
            }
        }
        // Those that are outdated are large, so they are not freed here.
        let outdated: Vec<_> = missing.iter().filter_map(|known| new_documents.remove(&known.position)).collect();
        drop_in_background(outdated, app);
        if !missing.is_empty() {
            return NextTask::WorkOut(missing);
        }
        files.clear();
        self.finish(ready.into_iter().filter_map(|(file, entry)| new_documents.remove(&file.position).map(|known| (file, entry, known))).collect(), app);
        NextTask::Nothing
    }

    /// Gives the documents `ready` their new texts on behalf of whoever wants that, and makes everything that the replacement has changed one action.
    fn finish(&self, ready: Vec<(FileToReplace, DocumentEntry, NewDocument)>, app: &mut App) {
        CommandDispatcher::run_for(app, self.origin, |origin_app| {
            let mut changed = mem::take(&mut *self.work.written_files.lock());
            LanguageHost::tell_of_changed_files(origin_app, changed.iter().map(|(_, file)| file.path().to_path_buf()).collect());
            for (file, entry, new_document) in ready {
                let (searched, changed_file) = self.change(&file, &entry, new_document, origin_app);
                self.work.add(file.position, searched);
                changed.extend(changed_file.map(|known| (file.position, known)));
            }
            changed.sort_by_key(|(position, _)| *position);
            GlobalActions::record(origin_app, self.description.clone(), changed.into_iter().map(|(_, file)| file).collect());
        });
    }

    /// Gives the document of `entry`, which shows `file`, its new text as one step. Returns what the results show of it, and what there is to take back.
    fn change(&self, file: &FileToReplace, entry: &DocumentEntry, new_document: NewDocument, app: &mut App) -> (SearchedFile, Option<ChangedFile>) {
        let NewDocument { change: prepared, replaced } = new_document;
        let before = prepared.before().clone();
        let ReplacedText { change, count, lines, .. } = match replaced {
            Ok(replaced) if replaced.count == 0 => return (SearchedFile::Searched { matching_line_count: 0, found: None }, None),
            Ok(replaced) => replaced,
            Err(reason) => return (file.unwritten(reason), None),
        };
        let made = match entry.put_change(prepared, self.description.clone(), app) {
            Ok(made) => made,
            Err(reason) => return (file.unwritten(reason), None),
        };
        // The lines have every edit that was made until now.
        let first_edit = self.service.upgrade().map(|service| service.read(app).edits.next_number());
        let changed = made.zip(entry.text_snapshot(app)).map(|(step_id, after)| ChangedFile::in_document(entry, step_id, change, (before, after), app));
        (file.replaced(count, lines, first_edit), changed)
    }
}

/// Holds the files `closed` so that they can be changed on disk, and puts those back into `files` that somebody else holds.
fn hold(closed: Vec<FileToReplace>, files: &mut Vec<FileToReplace>, app: &mut App) -> NextTask {
    let held_files = FilesInChange::of(app);
    let mut locked = Vec::new();
    for file in closed {
        match held_files.try_hold([file.real_path()]) {
            Ok(hold) => locked.push((file, hold)),
            Err(_) => files.push(file),
        }
    }
    if locked.is_empty() { NextTask::Wait } else { NextTask::ReplaceClosed(locked) }
}

/// Works out the new text of a document with all that follows from it, or returns `None` when the replacement is stopped.
fn work_out(
    work: &ReplacementWork,
    (pattern, replacement): &(Regex, PatternReplacement),
    DocumentToReplace { position, document, parts }: DocumentToReplace,
) -> Option<(usize, NewDocument)> {
    let text = document.snapshot().to_text();
    let replaced = ReplacedText::within((&text, parts.as_ref()), (pattern, replacement), work.should_keep_results_at(position), &work.shared.is_stopped)?;
    let edits = replaced.as_ref().map_or_else(|_| Vec::new(), |known| known.change.edits().to_vec());
    let new_document = match document.clone().change(edits) {
        Ok(change) => NewDocument { change, replaced },
        Err(error) => NewDocument { change: document.change(Vec::new()).ok()?, replaced: Err(format!("{error}.")) },
    };
    Some((position, new_document))
}
