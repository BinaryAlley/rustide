//! The [`GlobalActions`] type.

use std::{
    collections::{HashMap, HashSet},
    mem,
    path::Path,
    rc::Rc,
};

use gpui::{App, EntityId, Global, SharedString, Task};
use rustide_commands::{AgentPermission, CommandError};
use rustide_editor::StepId;
use rustide_host_protocol::FileEdits;
use serde_json::{Value, json};

use crate::{
    ChangedFile, DocumentEdits, DocumentEditsEvent, DocumentEntry, FileAccess, FileChangesError, FileRename, TextByReader, UndoDirection,
    document_editors::open_documents,
    drop_in_background,
    file_rename::PlacedRename,
    files_in_change::FileKey,
    global_action::{ActionRename, ChangePlace, GlobalAction},
    global_action_plan::{GlobalActionPlan, Steps},
    global_action_run::{register_questions, take},
    several_files_change::{self, ClosedFileHandling},
};

/// The actions that changed the text of several files at once, which Undo and Redo take back and make again in all of these (UNDOREDO-045 to UNDOREDO-057).
///
/// This is the extension point for whatever changes several files at once, such as Replace All. Its contract:
///
/// - What an answer of the language host changes, such as a quick action or a rename, goes to [`GlobalActions::change_files`] or
///   [`GlobalActions::change_and_write_files`], or to [`GlobalActions::change_files_and_rename`] when a file gets another name with it. They do all of the
///   following.
/// - Any other feature changes open documents with [`DocumentEntry::change_text`], each with one step, and closed files on disk. It holds a closed file with
///   [`crate::FilesInChange`] from before it looks whether the file is open until it was written, so that no editor reads it halfway.
/// - When all of it is done, it calls [`GlobalActions::record`] once, with every file that it changed and nothing else. It changes the open documents right
///   before, without letting anything else run in between, so that nobody can edit one of them while nobody knows yet that it belongs to the action.
/// - In return each changed document has one step with the action's description, and Undo, Redo, their lists and the two commands for global actions take the
///   whole action back or make it again in all files, or in none. Files are found where they are by then, open or closed, and what was changed in them since is
///   never lost: either the user is asked first, or nothing happens.
/// - It keeps all that is needed for as long as Rustide runs, also after the solution is closed. The feature keeps nothing for it.
#[derive(Debug, Default)]
pub struct GlobalActions {
    /// The actions that can be taken back, the latest last.
    done: Vec<GlobalAction>,
    /// The actions that can be made again, the one that was taken back last last.
    undone: Vec<GlobalAction>,
    /// The number of the last action.
    last_id: u64,
    /// The last time that an action was taken back or made again with files on disk, if there was one.
    operation: Option<GlobalOperation>,
}

/// Taking actions back, or making them again, where files on disk are written.
#[derive(Debug, Clone)]
struct GlobalOperation {
    /// Its number.
    number: u64,
    /// How it went.
    status: OperationStatus,
}

/// How taking actions back or making them again went.
#[derive(Debug, Clone)]
enum OperationStatus {
    /// Files are being written.
    Running,
    /// It was done in every file.
    Finished,
    /// It was done in none, for this reason.
    Stopped(TextByReader),
}

impl Global for GlobalActions {}

impl GlobalActions {
    /// Takes note that one action, called `description`, has changed `files`. When that is one open document only, it is an ordinary step of it. A closed file
    /// counts always, because nothing else could take the change back (FINDFILES-057).
    pub fn record(app: &mut App, description: SharedString, files: Vec<ChangedFile>) {
        Self::record_with_rename(app, description, files, None);
    }

    /// Takes note of an action as [`Self::record`] does, which has given a file a new name besides when there is a `rename`. It is an action of its own then
    /// in any case, because no document's steps could take the name back (RENAME-022).
    pub(crate) fn record_with_rename(app: &mut App, description: SharedString, files: Vec<ChangedFile>, rename: Option<PlacedRename>) {
        let is_ordinary = files.is_empty() || (files.len() == 1 && files.iter().all(|file| file.document().is_some()));
        if is_ordinary && rename.is_none() {
            return;
        }
        let actions = app.default_global::<Self>();
        actions.last_id = actions.last_id.saturating_add(1);
        let made = GlobalAction { id: actions.last_id, description, files, rename: rename.map(ActionRename::new) };
        // Closed files have no history that says so: what was taken back in them before does not fit them any more.
        let dropped: Vec<GlobalAction> = if actions.undone.is_empty() {
            Vec::new()
        } else {
            let changed: HashSet<FileKey> = made.keys().collect();
            actions.undone.extract_if(.., |action| action.keys().any(|key| changed.contains(&key))).collect()
        };
        actions.done.push(made);
        drop_in_background(dropped, app);
    }

    /// Lets every action find the file under its new name that `placed` has just renamed, or the files below the folder that it has.
    pub(crate) fn follow_rename(app: &mut App, placed: &PlacedRename) {
        let Some(actions) = Self::existing(app) else { return };
        let old_key = placed.old_key();
        for action in actions.done.iter_mut().chain(&mut actions.undone) {
            // The key of a folder is what those of everything below it begin with.
            for file in action.files.iter_mut().filter(|file| file.key().starts_with(old_key.as_ref())) {
                if let Some((path, destination)) = placed.place_after(file.path(), file.real_path()) {
                    file.follow_rename(&path, &destination);
                }
            }
            if let Some(rename) = &mut action.rename {
                rename.follow_folder(placed);
            }
        }
    }

    /// Takes note that the document at `path` was saved under another name. An action that has renamed the file can no longer take that back or make it again,
    /// because the document would not go along (RENAME-037).
    pub(crate) fn note_saved_elsewhere(app: &mut App, path: &Path) {
        let Some(actions) = Self::existing(app) else { return };
        for (list, next) in [(&mut actions.done, UndoDirection::Undo), (&mut actions.undone, UndoDirection::Redo)] {
            for rename in list.iter_mut().filter_map(|action| action.rename.as_mut()) {
                rename.note_saved_elsewhere(path, next);
            }
        }
    }

    /// Changes `files`, which an answer of the language host tells, as one action called `title`: in all of them or in none (RENAME-032). It is done on behalf
    /// of whoever wants it when this is called ([`crate::CommandDispatcher::origin`]).
    ///
    /// Every file is changed in its document and stays unsaved. One that is not open is read and compared with its hash, and then opened behind the others
    /// (QUICKACT-028). All that takes time happens in the background; the documents are changed in one turn, and only while each still has the text that the
    /// answer is for. The carets stay at their text, and the active document stays that. Undo takes the whole change back ([`Self::record`]).
    ///
    /// The checks come in this order: whether an agent may use every file, first by the names and then by where they lead (QUICKACT-030); whether the answer
    /// can be used at all (RENAME-033); then the files one by one. No file is opened before all of them have passed.
    ///
    /// The task ends when the change was made. Dropping it before gives the change up.
    ///
    /// # Errors
    ///
    /// The task returns why no document was changed. Those that were opened for the change are closed again then, unless the user has gone to them.
    pub fn change_files(app: &mut App, title: SharedString, files: Vec<FileEdits>) -> Task<Result<(), FileChangesError>> {
        several_files_change::change_files(app, title, (files, None), ClosedFileHandling::Opened)
    }

    /// Changes `files`, which an answer of the language host tells, as one action called `title`, as [`Self::change_files`] does, but opens none: a file that
    /// is open is changed in its document and stays unsaved, and every other one is written on disk (RENAME-019, RENAME-032). For what is expected to change
    /// files everywhere, such as a rename. There can be as many as an answer may have (RENAME-027).
    ///
    /// All files are read and checked before the first is written, and all are written before the first document changes. When anything stands in the way then,
    /// such as a file that another program holds or a document that was edited meanwhile, what was written is put back. Until the task ends nobody else in
    /// Rustide reads or changes the closed files, and Rustide does not end. A file keeps its encoding, its signature and its line ends. The language host is
    /// told of the files afterwards. Undo and Redo go through open and closed files together, also for a single closed file ([`Self::record`]).
    ///
    /// The checks are those of [`Self::change_files`] in the same order. An agent needs [`crate::CHANGE_CLOSED_FILES`] besides as soon as one file is
    /// not open (RENAME-034): that is asked once all files are known to be in its folders, and again right before the first is written.
    ///
    /// Dropping the task gives the change up as long as no document has changed. What was written is put back then too.
    ///
    /// # Errors
    ///
    /// The task returns why nothing was changed. With [`FileChangesError::NotPutBack`] some files on disk are not as they were, and it names them.
    pub fn change_and_write_files(app: &mut App, title: SharedString, files: Vec<FileEdits>) -> Task<Result<(), FileChangesError>> {
        several_files_change::change_files(app, title, (files, None), ClosedFileHandling::Written)
    }

    /// Changes `files` as [`Self::change_and_write_files`] does, and gives one file another name in the same action (RENAME-037). That file can be among
    /// `files`, which name it by its old path, or not, and there may be no `files` at all.
    ///
    /// First the closed files are written, then the file is renamed, and then the first open document changes. Another file is never replaced, also not one
    /// that another program makes at the last moment; the letter case alone can change (FILEOP-076). A document of the file goes along as it is: with its
    /// unsaved edits, its steps, its carets and its tab, and it is not saved by this (FILEOP-078). Saving it meanwhile waits. Undo and Redo change the name
    /// with the texts, also when only one document has changed. The language host, the projects, Git and the breakpoints are told (FILEOP-191).
    ///
    /// An agent needs [`crate::RENAME_AND_MOVE_FILES`] for the name, also when the file is open, and both paths have to be in its folders. That is asked before
    /// anything else and again right before the disk is touched, as it is for [`crate::CHANGE_CLOSED_FILES`]. Without the folders it hears nothing about either
    /// name.
    ///
    /// # Errors
    ///
    /// The task returns what [`Self::change_and_write_files`] does, and [`FileChangesError::Rename`] when the file cannot get the name. Nothing is changed
    /// then either.
    pub fn change_files_and_rename(app: &mut App, title: SharedString, files: Vec<FileEdits>, rename: FileRename) -> Task<Result<(), FileChangesError>> {
        several_files_change::change_files(app, title, (files, Some(rename)), ClosedFileHandling::Written)
    }

    /// Returns whether there is an action that `direction` can go through now: not while files are being written (UNDOREDO-055).
    pub(crate) fn has_last(direction: UndoDirection, app: &App) -> bool {
        Self::last(direction, app).is_some()
    }

    /// Returns what the last action that `direction` can go through is called (UNDOREDO-055), or `None` when there is none now. An agent that may not read the
    /// name gets the words that say so (UNDOREDO-063).
    pub(crate) fn last_name(direction: UndoDirection, app: &App) -> Option<Result<SharedString, String>> {
        Self::last(direction, app).map(|action| action.check_told(app).map(|()| action.description.clone()))
    }

    /// Returns the last action that `direction` can go through, or `None` when there is none or files are being written.
    fn last(direction: UndoDirection, app: &App) -> Option<&GlobalAction> {
        app.try_global::<Self>().filter(|actions| !actions.is_running())?.list(direction).last()
    }

    /// Returns the steps in the document with the view `view` whose names are kept from whoever asks right now, because they belong to actions that `direction`
    /// goes through and that changed a file in a closed folder too, each with the words that stand in the place of the name (UNDOREDO-063).
    pub(crate) fn withheld_steps(direction: UndoDirection, view: EntityId, app: &App) -> HashMap<StepId, String> {
        if FileAccess::now(app).is_unrestricted() {
            return HashMap::new();
        }
        let actions = app.try_global::<Self>().map_or_default(|known| known.list(direction));
        let in_document = actions.iter().filter(|action| action.steps_in(view).next().is_some());
        let withheld = in_document.filter_map(|action| action.check_told(app).err().map(|words| (action, words)));
        withheld.flat_map(|(action, words)| action.steps_in(view).map(move |step| (step, words.clone()))).collect()
    }

    /// Takes the last global action back, or makes the one that was taken back last again. Returns the number of the operation when files on disk are written,
    /// which goes on then (UNDOREDO-048, UNDOREDO-057).
    ///
    /// # Errors
    ///
    /// Returns why nothing was started.
    pub(crate) fn take_last(direction: UndoDirection, app: &mut App) -> Result<Option<u64>, String> {
        take(direction, Steps::LastAction, app)
    }

    /// Takes `count` steps of `entry` back, or makes them again. Those that belong to global actions change all files of these (UNDOREDO-046, UNDOREDO-053).
    /// Returns the number of the operation when files on disk are written, which goes on then.
    ///
    /// # Errors
    ///
    /// Returns why nothing was started.
    pub(crate) fn take_steps(direction: UndoDirection, count: usize, entry: &DocumentEntry, app: &mut App) -> Result<Option<u64>, String> {
        if Self::has_steps_in(direction, entry.view().entity_id(), app) {
            take(direction, Steps::Of { entry: Box::new(entry.clone()), count }, app)
        } else {
            entry.take_steps(direction, count, app).map(|()| None)
        }
    }

    /// Returns the permissions that an agent needs to take `steps` in `direction`: one when files on disk are written (FINDFILES-059), and one when a file gets
    /// another name (RENAME-034).
    pub(crate) fn agent_needs(direction: UndoDirection, steps: &Steps, app: &App) -> Vec<&'static AgentPermission> {
        let is_relevant = match steps {
            Steps::LastAction => Self::has_last(direction, app),
            Steps::Of { entry, .. } => Self::has_steps_in(direction, entry.view().entity_id(), app),
        };
        if !is_relevant {
            return Vec::new();
        }
        GlobalActionPlan::new(direction, steps, app).map_or_else(|_| Vec::new(), |plan| plan.permissions())
    }

    /// Follows the documents, and registers the questions about global actions.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when one of them is already registered.
    pub(crate) fn register(app: &mut App) -> Result<(), CommandError> {
        register_questions(app)?;
        DocumentEdits::follow(app, Rc::new(Self::follow_edits));
        Ok(())
    }

    /// Returns the actions that `direction` goes through, the next one last.
    pub(crate) fn list(&self, direction: UndoDirection) -> &[GlobalAction] {
        match direction {
            UndoDirection::Undo => &self.done,
            UndoDirection::Redo => &self.undone,
        }
    }

    /// Returns whether files on disk are being written right now.
    pub(crate) fn is_running(&self) -> bool {
        self.operation.as_ref().is_some_and(|operation| matches!(operation.status, OperationStatus::Running))
    }

    /// Takes note that files on disk are going to be written, and returns the number of that operation.
    pub(crate) fn begin(app: &mut App) -> u64 {
        let actions = app.default_global::<Self>();
        let number = actions.operation.as_ref().map_or(0, |last| last.number).saturating_add(1);
        actions.operation = Some(GlobalOperation { number, status: OperationStatus::Running });
        number
    }

    /// Takes note of how writing files ended.
    pub(crate) fn end(app: &mut App, outcome: Result<(), TextByReader>) {
        if let Some(operation) = &mut app.default_global::<Self>().operation {
            operation.status = outcome.map_or_else(OperationStatus::Stopped, |()| OperationStatus::Finished);
        }
    }

    /// Takes note that `direction` was done with the actions `ids`, in this order. `place_of` returns where a file of an action was changed for that.
    pub(crate) fn mark_taken(app: &mut App, direction: UndoDirection, ids: &[u64], place_of: impl Fn(u64, &ChangedFile, &App) -> ChangePlace) {
        let mut actions = mem::take(app.default_global::<Self>());
        for id in ids {
            let (from, to) = match direction {
                UndoDirection::Undo => (&mut actions.done, &mut actions.undone),
                UndoDirection::Redo => (&mut actions.undone, &mut actions.done),
            };
            let Some(place) = from.iter().position(|action| action.id == *id) else { continue };
            let mut action = from.remove(place);
            for file in &mut action.files {
                file.place = place_of(*id, file, app);
            }
            to.push(action);
        }
        app.set_global(actions);
    }

    /// Makes the steps of the actions `ids` ordinary ones of their documents (UNDOREDO-050).
    pub(crate) fn dissolve(app: &mut App, ids: &[u64]) {
        let actions = app.default_global::<Self>();
        let is_meant = |action: &mut GlobalAction| ids.contains(&action.id);
        let dropped: Vec<GlobalAction> = actions.done.extract_if(.., is_meant).chain(actions.undone.extract_if(.., is_meant)).collect();
        drop_in_background(dropped, app);
    }

    /// Returns whether an action that `direction` goes through has a step in the document with the view `view`.
    fn has_steps_in(direction: UndoDirection, view: EntityId, app: &App) -> bool {
        app.try_global::<Self>().is_some_and(|actions| actions.list(direction).iter().any(|action| action.steps_in(view).next().is_some()))
    }

    /// Takes note of what happened to a document.
    fn follow_edits(event: DocumentEditsEvent<'_>, app: &mut App) {
        match event {
            DocumentEditsEvent::Edited { path, .. } => Self::follow_edit(path, app),
            DocumentEditsEvent::Saved { path, unsaved_count } => {
                let saved_count = DocumentEdits::edit_count(app, path).saturating_sub(unsaved_count);
                let Some(actions) = Self::existing(app) else { return };
                let files = actions.done.iter_mut().chain(&mut actions.undone).flat_map(|action| &mut action.files).filter(|file| file.path() == path);
                for document in files.filter_map(ChangedFile::document_mut) {
                    document.mark_saved(saved_count);
                }
            }
            DocumentEditsEvent::Discarded { path } => {
                let Some(actions) = Self::existing(app) else { return };
                for (list, last) in [(&mut actions.done, UndoDirection::Redo), (&mut actions.undone, UndoDirection::Undo)] {
                    for action in list.iter_mut() {
                        close_without_saving(&mut action.files, path, last);
                    }
                    list.retain(|action| !action.files.is_empty() || action.rename.is_some());
                }
            }
        }
    }

    /// Looks, after the document at `path` was edited, whether the actions that could be made again in it still can. A new edit throws the steps away that were
    /// taken back, and the parts of these actions in other files are ordinary steps then (UNDOREDO-050).
    fn follow_edit(path: &Path, app: &mut App) {
        let is_concerned = |file: &ChangedFile| file.document().is_some() && file.path() == path;
        if !app.try_global::<Self>().is_some_and(|actions| actions.undone.iter().any(|action| action.files.iter().any(is_concerned))) {
            return;
        }
        let path = path.to_path_buf();
        // The document is being updated and cannot be read now.
        app.defer(move |later_app| {
            let Some(entry) = open_documents(later_app).into_iter().find(|entry| entry.path() == path) else { return };
            let view = entry.view().entity_id();
            let left: HashSet<StepId> =
                entry.step_ids(UndoDirection::Redo, 0..entry.step_count(UndoDirection::Redo, later_app), later_app).into_iter().collect();
            if let Some(actions) = Self::existing(later_app) {
                actions.undone.retain(|action| action.steps_in(view).all(|step| left.contains(&step)));
            }
        });
    }

    /// Returns the actions for changing them, if there were any yet.
    fn existing(app: &mut App) -> Option<&mut Self> {
        app.has_global::<Self>().then(|| app.global_mut::<Self>())
    }

    /// Returns the last time that an action was undone or redone with files on disk, as automation shows it, or null when there was none. Whoever was told the
    /// number of the operation finds here how it went.
    pub(crate) fn last_operation(app: &App) -> Value {
        let operation = app.try_global::<Self>().and_then(|actions| actions.operation.as_ref());
        operation.map_or(Value::Null, |known| {
            let (status, reason) = match &known.status {
                OperationStatus::Running => ("running", None),
                OperationStatus::Finished => ("finished", None),
                OperationStatus::Stopped(reason) => ("stopped", Some(reason.for_reader(&FileAccess::now(app)))),
            };
            json!({ "operation": known.number, "status": status, "reason": reason })
        })
    }
}

/// Follows the files of an action after the document at `path` was closed without saving, when `last` is what was done with the action last. The file on disk
/// stands for the document from then on if it has that too. Otherwise it never got it, and does not belong to the action any more (UNDOREDO-051).
fn close_without_saving(files: &mut Vec<ChangedFile>, path: &Path, last: UndoDirection) {
    files.retain_mut(|file| {
        if file.path() != path {
            return true;
        }
        let Some(document) = file.document() else { return true };
        let is_on_disk = document.is_on_disk_after(last);
        if is_on_disk {
            file.place = ChangePlace::Disk;
        }
        is_on_disk
    });
}
