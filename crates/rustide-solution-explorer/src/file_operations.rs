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
use rustide_user_interface::{FileAccess, WorkInProgress};
use serde_json::{Value, json};

use crate::{
    item_creation::CreationFailure,
    reference_change::{NOT_CHANGED, UNNAMED_PROJECT, file_name, project_name},
};

/// How many operations are remembered (FILEOP-213).
const REMEMBERED_COUNT: usize = 20;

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
    /// The folder or the project file that it changes, as the user sees it.
    target: String,
    /// The project file that the target is, if it is one that an agent is told only when it may use it (REFS-056).
    target_file: Option<PathBuf>,
    /// How many items are done.
    done: usize,
    /// How many items there are.
    total: usize,
    /// How it ended, or that it runs.
    result: OperationResult,
    /// The item that failed, and why.
    failure: Option<CreationFailure>,
    /// The project files that the failure names, of which an agent is told only when it may use them all (REFS-056).
    failure_files: Vec<PathBuf>,
}

/// What an operation on files does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileOperationKind {
    /// It makes the files and folders that the user named.
    AddNewItem,
    /// It makes a folder.
    AddNewFolder,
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
            target_file: None,
            done: 0,
            total,
            result: OperationResult::Running,
            failure: None,
            failure_files: Vec::new(),
        });
        if self.operations.len() > REMEMBERED_COUNT {
            self.operations.pop_front();
        }
        self.running = Some(RunningOperation { stop, takes_long: false, _delay: delay });
        number
    }

    /// Says that the target of the last operation is the project file at `path`.
    pub(crate) fn set_target_file(&mut self, path: PathBuf) {
        if let Some(operation) = self.operations.back_mut() {
            operation.target_file = Some(path);
        }
    }

    /// Returns the project file that the last operation changes, if it changes one.
    pub(crate) fn target_file(&self) -> Option<&PathBuf> {
        self.operations.back()?.target_file.as_ref()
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
            Some(FileOperation { kind: FileOperationKind::AddNewItem | FileOperationKind::AddNewFolder, .. }) | None => {
                format!("Adding {}...", self.progress_text())
            }
        }
    }

    /// Records that the running operation ended with `result`, because of `failure` when an item failed.
    pub(crate) fn finish(&mut self, result: OperationResult, failure: Option<CreationFailure>) {
        self.running = None;
        if let Some(operation) = self.operations.back_mut() {
            operation.result = result;
            operation.failure = failure;
        }
    }

    /// Records that the running operation failed because of `failure`, which names the project files `files`.
    pub(crate) fn fail(&mut self, failure: CreationFailure, files: Vec<PathBuf>) {
        if let Some(operation) = self.operations.back_mut() {
            operation.failure_files = files;
        }
        self.finish(OperationResult::Failed, Some(failure));
    }

    /// Returns the operations as state (FILEOP-213).
    pub(crate) fn to_json(&self) -> Value {
        let operations: Vec<Value> = self.operations.iter().map(FileOperation::to_json).collect();
        json!({ "operations": operations })
    }

    /// Returns the operations as state for whoever has `access`. A project that they may not use is not named (REFS-056).
    pub(crate) fn to_json_for(&self, access: &FileAccess) -> Value {
        if access.is_unrestricted() {
            return self.to_json();
        }
        let operations: Vec<Value> = self.operations.iter().map(|operation| operation.for_reader(access).to_json()).collect();
        json!({ "operations": operations })
    }
}

impl FileOperation {
    /// Returns the operation as somebody with `access` is told of it.
    fn for_reader(&self, access: &FileAccess) -> Self {
        let is_hidden = |file: &&PathBuf| access.check(file, None).is_err();
        let target = if self.target_file.iter().any(|file| is_hidden(&file)) { UNNAMED_PROJECT.to_owned() } else { self.target.clone() };
        let hidden: Vec<&PathBuf> = self.failure_files.iter().filter(is_hidden).collect();
        let failure = self.failure.clone().map(|failure| {
            if hidden.is_empty() {
                return failure;
            }
            let is_item_hidden = hidden.iter().any(|file| failure.item == project_name(file) || failure.item == file_name(file));
            let item = if is_item_hidden { UNNAMED_PROJECT.to_owned() } else { failure.item };
            CreationFailure { item, reason: NOT_CHANGED.to_owned(), message: NOT_CHANGED.to_owned() }
        });
        Self { target, failure, target_file: None, failure_files: Vec::new(), ..*self }
    }

    /// Returns the operation as state.
    fn to_json(&self) -> Value {
        let failures: Vec<Value> = self.failure.iter().map(|failure| json!({ "item": failure.item, "reason": failure.reason })).collect();
        json!({
            "number": self.number,
            "kind": match self.kind {
                FileOperationKind::AddNewItem => "add-new-item",
                FileOperationKind::AddNewFolder => "add-new-folder",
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
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/file_operations.rs"]
mod tests;
