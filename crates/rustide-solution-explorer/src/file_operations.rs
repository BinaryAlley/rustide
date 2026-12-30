//! The [`FileOperations`] type.

use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gpui::Task;
use rustide_user_interface::{FileAccess, OUTSIDE_PROJECT, WorkInProgress, with_restore_refusal};
use serde_json::{Value, json};

use crate::{
    item_creation::CreationFailure,
    reference_change::{NOT_CHANGED, file_name, project_name},
};

/// How many operations are remembered (FILEOP-213).
const REMEMBERED_COUNT: usize = 20;

/// How many of several items the target of an operation names (FILEOP-213).
const NAMED_COUNT: usize = 3;

/// What an agent reads in the place of the folder that something was added to, when it may not use it (FILEOP-217).
pub(crate) const OUTSIDE_FOLDER: &str = "a folder outside the folders AI agents may use";

/// What an agent reads in the place of an item that it may not use, such as one that could not be added to such a folder.
pub(crate) const OUTSIDE_ITEM: &str = "an item outside the folders AI agents may use";

/// What an agent reads in the place of the reason why something was not renamed that it may not use (FILEOP-217).
pub(crate) const NOT_RENAMED: &str = "The item could not be renamed.";

/// The same for something that was not deleted, or not taken out of its project.
pub(crate) const NOT_DELETED: &str = "The item could not be deleted.";

/// The same for something that was not put on the clipboard.
pub(crate) const NOT_COPIED: &str = "The item could not be copied.";

/// The same for something that was not taken out of its project, or not brought into one.
pub(crate) const NOT_CHANGED_IN_PROJECT: &str = "The project of the item could not be changed.";

/// The same for something that was not added.
pub(crate) const NOT_ADDED: &str = "The item could not be added.";

/// The operations on files that the Solution Explorer ran last and the one that runs: one at a time (FILEOP-004, FILEOP-213).
#[derive(Debug, Default)]
pub(crate) struct FileOperations {
    /// The operations, oldest first. Only the last one can be running.
    operations: VecDeque<FileOperation>,
    /// The number of the last operation.
    last_number: u64,
    /// What belongs to the running operation, while one runs.
    running: Option<RunningOperation>,
    /// Knows when something is being made on the disk.
    under_way: WorkInProgress,
}

/// An operation on files, as its state tells it.
#[derive(Debug)]
struct FileOperation {
    /// Its number.
    number: u64,
    /// What it does.
    kind: FileOperationKind,
    /// The folder or the project file that it changes, or the item that it renames, as the user sees it.
    target: String,
    /// The project file, the folder or the items that the target names, once they are known. An agent is told of it only when it may use all of them
    /// (REFS-056, FILEOP-217).
    target_files: Vec<PathBuf>,
    /// How many items are done.
    done: usize,
    /// How many items there are.
    total: usize,
    /// How it ended, or that it runs.
    result: OperationResult,
    /// Whether it has begun to change something. A deletion waits for an answer first.
    has_begun: bool,
    /// The items that failed, and why.
    failures: Vec<CreationFailure>,
    /// The project files that the failures name, or the folder that has the item, of which an agent is told only when it may use them all (REFS-056,
    /// FILEOP-217).
    failure_files: Vec<PathBuf>,
    /// Why the packages were not restored after it, if they should have been (REFS-011).
    restore_refusal: Option<String>,
}

/// What an operation on files does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileOperationKind {
    /// It makes the files and folders that the user named.
    AddNewItem,
    /// It makes a folder.
    AddNewFolder,
    /// It gives a file or folder another name.
    Rename,
    /// It deletes files and folders (FILEOP-050).
    Delete,
    /// It puts files and folders on the clipboard to be copied (FILEOP-120).
    Copy,
    /// It puts files and folders on the clipboard to be moved (FILEOP-120).
    Cut,
    /// It brings the files and folders on the clipboard into a project (FILEOP-122).
    Paste,
    /// It copies existing files into a project (FILEOP-035).
    AddExistingItem,
    /// It has a project link to existing files (FILEOP-036).
    AddLink,
    /// It moves files and folders to a project or folder without the clipboard (FILEOP-152).
    MoveTo,
    /// It copies files and folders there without the clipboard.
    CopyTo,
    /// It has a project link to files without the clipboard.
    LinkTo,
    /// It takes files out of a project that only links to them (FILEOP-170).
    RemoveLinks,
    /// It takes files and folders out of a project (FILEOP-220).
    ExcludeFromProject,
    /// It brings files and folders into a project in whose folder they are (FILEOP-221).
    IncludeInProject,
    /// It adds references between projects to a project file, and removes some (REFS-013).
    ChangeProjectReferences,
}

/// How an operation ended, or that it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OperationResult {
    /// It runs.
    Running,
    /// Everything was done.
    Succeeded,
    /// An item failed.
    Failed,
    /// The user stopped it.
    Stopped,
}

/// What belongs to an operation while it runs.
#[derive(Debug)]
struct RunningOperation {
    /// Set to stop it after the current item.
    stop: Arc<AtomicBool>,
    /// Whether it runs long enough for the progress line.
    takes_long: bool,
    /// The task that waits until it takes long.
    _delay: Task<()>,
}

impl FileOperations {
    /// Records that an operation of the kind `kind` with `total` items in `target` starts, and returns its number. It can be stopped through `stop`; `delay`
    /// calls [`Self::mark_long`] when it takes long, and ends with it.
    pub(crate) fn start(&mut self, kind: FileOperationKind, target: String, total: usize, stop: Arc<AtomicBool>, delay: Task<()>) -> u64 {
        self.last_number = self.last_number.saturating_add(1);
        let number = self.last_number;
        self.operations.push_back(FileOperation {
            number,
            kind,
            target,
            target_files: Vec::new(),
            done: 0,
            total,
            result: OperationResult::Running,
            has_begun: false,
            failures: Vec::new(),
            failure_files: Vec::new(),
            restore_refusal: None,
        });
        if self.operations.len() > REMEMBERED_COUNT {
            self.operations.pop_front();
        }
        self.running = Some(RunningOperation { stop, takes_long: false, _delay: delay });
        number
    }

    /// Says that the target of the last operation is the project file or the folder at `path`.
    pub(crate) fn set_target_file(&mut self, path: PathBuf) {
        if let Some(operation) = self.operations.back_mut() {
            operation.target_files = vec![path];
        }
    }

    /// Says that the target of the last operation names the first of the items at `paths`, as [`target_of_several`] does.
    pub(crate) fn set_target_items<'path>(&mut self, paths: impl Iterator<Item = &'path PathBuf>) {
        if let Some(operation) = self.operations.back_mut() {
            operation.target_files = paths.take(NAMED_COUNT).cloned().collect();
        }
    }

    /// Returns the files that the target of the last operation names, as what a text about it names.
    pub(crate) fn target_files(&self) -> Vec<PathBuf> {
        self.operations.back().map_or_default(|operation| operation.target_files.clone())
    }

    /// Returns the number of the running operation, while one runs.
    pub(crate) fn running_number(&self) -> Option<u64> {
        self.running.as_ref().map(|_| self.last_number)
    }

    /// Returns whether an operation runs.
    pub(crate) const fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Returns whether an operation runs that takes long enough for the progress line (FILEOP-004).
    pub(crate) fn takes_long(&self) -> bool {
        self.running.as_ref().is_some_and(|running| running.takes_long)
    }

    /// Records that the running operation takes long.
    pub(crate) const fn mark_long(&mut self) {
        if let Some(running) = &mut self.running {
            running.takes_long = true;
        }
    }

    /// Has the running operation stop after the current item. Returns whether one runs.
    pub(crate) fn stop(&self) -> bool {
        if let Some(running) = &self.running {
            running.stop.store(true, Ordering::Relaxed);
        }
        self.is_running()
    }

    /// Returns what knows when something is being made on the disk. Each operation says so there.
    pub(crate) const fn under_way(&self) -> &WorkInProgress {
        &self.under_way
    }

    /// Records that the running operation has done `done` items.
    pub(crate) fn set_done(&mut self, done: usize) {
        if let Some(operation) = self.operations.back_mut() {
            operation.done = done;
        }
    }

    /// Records that the running operation begins to change something, with `total` items.
    pub(crate) fn begin(&mut self, total: usize) {
        if let Some(operation) = self.operations.back_mut() {
            operation.has_begun = true;
            operation.total = total;
        }
    }

    /// Returns how far the last operation came, as the status bar says it, such as "3 of 10 items".
    pub(crate) fn progress_text(&self) -> String {
        let (done, total) = self.operations.back().map_or((0, 0), |operation| (operation.done, operation.total));
        let noun = if total == 1 { "item" } else { "items" };
        format!("{done} of {total} {noun}")
    }

    /// Returns what the status bar says while the last operation takes long.
    pub(crate) fn long_text(&self) -> String {
        match self.operations.back() {
            Some(FileOperation { kind: FileOperationKind::ChangeProjectReferences, target, .. }) => format!("Changing {target}..."),
            Some(FileOperation { kind: FileOperationKind::Rename, target, .. }) => format!("Renaming {target}..."),
            Some(FileOperation { kind: FileOperationKind::Delete, has_begun: true, .. }) => format!("Deleting {}...", self.progress_text()),
            Some(FileOperation { kind: FileOperationKind::Delete, target, .. }) => format!("Looking at {target}..."),
            Some(FileOperation { kind: FileOperationKind::RemoveLinks, target, .. }) => format!("Removing {target}..."),
            Some(FileOperation { kind: FileOperationKind::ExcludeFromProject, target, .. }) => format!("Excluding {target}..."),
            Some(FileOperation { kind: FileOperationKind::IncludeInProject, target, .. }) => format!("Including {target}..."),
            Some(FileOperation { kind: FileOperationKind::Copy, target, .. }) => format!("Copying {target}..."),
            Some(FileOperation { kind: FileOperationKind::Cut, target, .. }) => format!("Cutting {target}..."),
            Some(FileOperation { kind: FileOperationKind::Paste, has_begun: true, .. }) => format!("Pasting {}...", self.progress_text()),
            Some(FileOperation { kind: FileOperationKind::MoveTo, has_begun: true, .. }) => format!("Moving {}...", self.progress_text()),
            Some(FileOperation { kind: FileOperationKind::CopyTo, has_begun: true, .. }) => format!("Copying {}...", self.progress_text()),
            Some(FileOperation { kind: FileOperationKind::LinkTo, has_begun: true, .. }) => format!("Linking {}...", self.progress_text()),
            Some(FileOperation {
                kind:
                    FileOperationKind::Paste
                    | FileOperationKind::AddExistingItem
                    | FileOperationKind::AddLink
                    | FileOperationKind::MoveTo
                    | FileOperationKind::CopyTo
                    | FileOperationKind::LinkTo,
                has_begun: false,
                ..
            }) => "Looking at the files...".to_owned(),
            Some(FileOperation {
                kind: FileOperationKind::AddNewItem | FileOperationKind::AddNewFolder | FileOperationKind::AddExistingItem | FileOperationKind::AddLink,
                ..
            })
            | None => format!("Adding {}...", self.progress_text()),
        }
    }

    /// Returns what an agent is told instead of [`Self::long_text`] when it may not use the target. How many items are added names nothing.
    pub(crate) fn unnamed_long_text(&self) -> String {
        match self.operations.back() {
            Some(FileOperation { kind: FileOperationKind::ChangeProjectReferences, .. }) => format!("Changing {OUTSIDE_PROJECT}..."),
            Some(FileOperation { kind: FileOperationKind::Rename, .. }) => format!("Renaming {OUTSIDE_ITEM}..."),
            Some(FileOperation { kind: FileOperationKind::Delete, has_begun: false, .. }) => format!("Looking at {OUTSIDE_ITEM}..."),
            Some(FileOperation { kind: FileOperationKind::RemoveLinks, .. }) => format!("Removing {OUTSIDE_ITEM}..."),
            Some(FileOperation { kind: FileOperationKind::ExcludeFromProject, .. }) => format!("Excluding {OUTSIDE_ITEM}..."),
            Some(FileOperation { kind: FileOperationKind::IncludeInProject, .. }) => format!("Including {OUTSIDE_ITEM}..."),
            Some(FileOperation { kind: FileOperationKind::Copy, .. }) => format!("Copying {OUTSIDE_ITEM}..."),
            Some(FileOperation { kind: FileOperationKind::Cut, .. }) => format!("Cutting {OUTSIDE_ITEM}..."),
            Some(FileOperation {
                kind:
                    FileOperationKind::AddNewItem
                    | FileOperationKind::AddNewFolder
                    | FileOperationKind::Delete
                    | FileOperationKind::Paste
                    | FileOperationKind::AddExistingItem
                    | FileOperationKind::AddLink
                    | FileOperationKind::MoveTo
                    | FileOperationKind::CopyTo
                    | FileOperationKind::LinkTo,
                ..
            })
            | None => self.long_text(),
        }
    }

    /// Returns whether the running operation is Paste.
    pub(crate) fn is_pasting(&self) -> bool {
        self.is_running() && self.operations.back().is_some_and(|operation| operation.kind == FileOperationKind::Paste)
    }

    /// Records that the running operation has done everything.
    pub(crate) fn complete(&mut self) {
        if let Some(operation) = self.operations.back_mut() {
            operation.done = operation.total;
        }
        self.finish(OperationResult::Succeeded, None);
    }

    /// Records that the running operation ended with `result`, because of `failure` when an item failed.
    pub(crate) fn finish(&mut self, result: OperationResult, failure: Option<CreationFailure>) {
        self.running = None;
        if let Some(operation) = self.operations.back_mut() {
            operation.result = result;
            operation.failures.extend(failure);
        }
    }

    /// Records that the running operation failed because of `failure`, which names the project files `files` or something in the
    /// folder that they are.
    pub(crate) fn fail(&mut self, failure: CreationFailure, files: Vec<PathBuf>) {
        if let Some(operation) = self.operations.back_mut() {
            operation.failure_files = files;
        }
        self.finish(OperationResult::Failed, Some(failure));
    }

    /// Records that items of the running operation failed because of `failures`, which name `files`.
    pub(crate) fn fail_several(&mut self, failures: Vec<CreationFailure>, files: Vec<PathBuf>) {
        if let Some(operation) = self.operations.back_mut() {
            operation.failures = failures;
            operation.failure_files = files;
        }
        self.finish(OperationResult::Failed, None);
    }

    /// Records that the last operation has succeeded, but the packages were not restored after it because of `refusal` (REFS-011).
    pub(crate) fn set_restore_refusal(&mut self, refusal: String) {
        if let Some(operation) = self.operations.back_mut() {
            operation.restore_refusal = Some(refusal);
        }
    }

    /// Returns the operations as state (FILEOP-213).
    pub(crate) fn to_json(&self) -> Value {
        let operations: Vec<Value> = self.operations.iter().map(FileOperation::to_json).collect();
        json!({ "operations": operations })
    }

    /// Returns the operations as state for whoever has `access`. A project or a folder that they may not use is not named (REFS-056, FILEOP-217).
    pub(crate) fn to_json_for(&self, access: &FileAccess) -> Value {
        if access.is_unrestricted() {
            return self.to_json();
        }
        let operations: Vec<Value> = self.operations.iter().map(|operation| operation.for_reader(access).to_json()).collect();
        json!({ "operations": operations })
    }
}

/// Returns the target of an operation on several items with the names `names`: the first ones, and how many more there are (FILEOP-213).
pub(crate) fn target_of_several(names: impl ExactSizeIterator<Item = String>) -> String {
    let further_count = names.len().saturating_sub(NAMED_COUNT);
    let first_ones = names.take(NAMED_COUNT).collect::<Vec<_>>().join(", ");
    if further_count == 0 { first_ones } else { format!("{first_ones} and {further_count} more") }
}

impl FileOperation {
    /// Returns the operation as somebody with `access` is told of it.
    fn for_reader(&self, access: &FileAccess) -> Self {
        let is_hidden = |file: &&PathBuf| access.check(file, None).is_err();
        let (is_about_item, unnamed_target, reason) = match self.kind {
            FileOperationKind::AddNewItem
            | FileOperationKind::AddNewFolder
            | FileOperationKind::Paste
            | FileOperationKind::AddExistingItem
            | FileOperationKind::AddLink
            | FileOperationKind::MoveTo
            | FileOperationKind::CopyTo
            | FileOperationKind::LinkTo => (true, OUTSIDE_FOLDER, NOT_ADDED),
            FileOperationKind::Rename => (true, OUTSIDE_ITEM, NOT_RENAMED),
            FileOperationKind::Delete | FileOperationKind::RemoveLinks => (true, OUTSIDE_ITEM, NOT_DELETED),
            FileOperationKind::ExcludeFromProject | FileOperationKind::IncludeInProject => (true, OUTSIDE_ITEM, NOT_CHANGED_IN_PROJECT),
            FileOperationKind::Copy | FileOperationKind::Cut => (true, OUTSIDE_ITEM, NOT_COPIED),
            FileOperationKind::ChangeProjectReferences => (false, OUTSIDE_PROJECT, NOT_CHANGED),
        };
        let target = if self.target_files.iter().any(|file| is_hidden(&file)) { unnamed_target.to_owned() } else { self.target.clone() };
        let hidden: Vec<&PathBuf> = self.failure_files.iter().filter(is_hidden).collect();
        let told = |failure: CreationFailure| {
            if hidden.is_empty() {
                return failure;
            }
            if is_about_item {
                return CreationFailure { item: OUTSIDE_ITEM.to_owned(), reason: reason.to_owned(), message: reason.to_owned() };
            }
            let is_item_hidden = hidden.iter().any(|file| failure.item == project_name(file) || failure.item == file_name(file));
            let item = if is_item_hidden { OUTSIDE_PROJECT.to_owned() } else { failure.item };
            CreationFailure { item, reason: reason.to_owned(), message: reason.to_owned() }
        };
        let failures = self.failures.iter().cloned().map(told).collect();
        Self { target, failures, target_files: Vec::new(), failure_files: Vec::new(), restore_refusal: self.restore_refusal.clone(), ..*self }
    }

    /// Returns the operation as state.
    fn to_json(&self) -> Value {
        let failures: Vec<Value> = self.failures.iter().map(|failure| json!({ "item": failure.item, "reason": failure.reason })).collect();
        let state = json!({
            "number": self.number,
            "kind": match self.kind {
                FileOperationKind::AddNewItem => "add-new-item",
                FileOperationKind::AddNewFolder => "add-new-folder",
                FileOperationKind::Rename => "rename",
                FileOperationKind::Delete => "delete",
                FileOperationKind::Copy => "copy",
                FileOperationKind::Cut => "cut",
                FileOperationKind::Paste => "paste",
                FileOperationKind::AddExistingItem => "add-existing-item",
                FileOperationKind::AddLink => "add-existing-item-as-link",
                FileOperationKind::MoveTo => "move-to",
                FileOperationKind::CopyTo => "copy-to",
                FileOperationKind::LinkTo => "link-to",
                FileOperationKind::RemoveLinks => "remove-links",
                FileOperationKind::ExcludeFromProject => "exclude-from-project",
                FileOperationKind::IncludeInProject => "include-in-project",
                FileOperationKind::ChangeProjectReferences => "change-project-references",
            },
            "target": self.target,
            "done": self.done,
            "total": self.total,
            "result": match self.result {
                OperationResult::Running => "running",
                OperationResult::Succeeded => "succeeded",
                OperationResult::Failed => "failed",
                OperationResult::Stopped => "stopped",
            },
            "failures": failures,
        });
        with_restore_refusal(state, self.restore_refusal.as_deref())
    }
}

#[cfg(test)]
#[path = "../tests/unit/file_operations.rs"]
mod tests;
