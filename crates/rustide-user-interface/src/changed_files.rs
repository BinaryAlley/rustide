//! Files with unsaved changes that are not open documents, such as the solution and project files of the build system (FILECMD-030, BUILDCONFIG-052).
//!
//! This is the extension point for them. A feature registers one [`ChangedFilesHook`]:
//!
//! - `changed_files` returns, from memory, the paths of its files that have unsaved changes.
//! - `save` starts writing them and returns a task for the writing, or `None` when there is nothing to save. With `None` as the scope it saves every changed
//!   file; with a list of paths it saves only those there.
//!
//! Save All, Save Selected Items (for the files its selected items cover) and the saving before a build use the hook, and so do closing the solution
//! and exiting Rustide (EXITING-005). Rustide does not end while a task still writes, for as long as it waits for documents too (EXITING-011).
//!
//! `save` is called while the command runs that wants the files saved, or the answer that does, so [`crate::FileAccess::now`] is there the access of whoever
//! saves. A feature writes no file for them that this access refuses: it leaves the file changed and ends its task with the file and the reason
//! (BUILDCONFIG-054). Save All and Save Selected Items tell an agent in their result which of the listed files its access refuses by their names
//! (MCPOPTIONS-054).

use std::{fmt, path::PathBuf, rc::Rc};

use gpui::{App, Global, Task};

use crate::DocumentEntry;

/// Starts saving the changed files one feature holds, when they are in `only`, or all of them when it is `None`. Returns `None` when it has nothing to save.
/// The task ends with the message for the status bar when something could not be saved, or with `Ok` when all was written.
pub type ChangedFileSaver = Rc<dyn Fn(&mut App, Option<&[PathBuf]>) -> Option<Task<Result<(), String>>>>;

/// Returns, from memory, the paths of the files of one feature that have unsaved changes.
pub type ChangedFileLister = Rc<dyn Fn(&App) -> Vec<PathBuf>>;

/// What a feature registers for its files that are not open documents (FILECMD-030, BUILDCONFIG-052).
#[derive(Clone)]
pub struct ChangedFilesHook {
    /// The paths of the files that have unsaved changes.
    pub changed_files: ChangedFileLister,
    /// Saves them, all or only those in a scope.
    pub save: ChangedFileSaver,
}

impl fmt::Debug for ChangedFilesHook {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ChangedFilesHook").finish_non_exhaustive()
    }
}

/// The hooks of the features that have changed files, in the order they registered.
#[derive(Default)]
pub(crate) struct ChangedFiles {
    /// The hooks.
    hooks: Vec<ChangedFilesHook>,
}

impl Global for ChangedFiles {}

/// Registers `hook`, which Save All, Save Selected Items, the saving before a build, closing the solution and exiting use for the files that are not documents
/// (FILECMD-030, BUILD-020, BUILDCONFIG-052, EXITING-005).
pub fn register_changed_files(app: &mut App, hook: ChangedFilesHook) {
    app.default_global::<ChangedFiles>().hooks.push(hook);
}

/// Returns the paths of all features' files that have unsaved changes, in the order they registered.
pub fn changed_files(app: &App) -> Vec<PathBuf> {
    let hooks: Vec<ChangedFilesHook> = app.try_global::<ChangedFiles>().map_or_default(|changed| changed.hooks.clone());
    hooks.iter().flat_map(|hook| (hook.changed_files)(app)).collect()
}

/// Starts saving every feature's changed files and returns the tasks. Empty when no feature has anything to save.
pub(crate) fn save_changed_files(app: &mut App) -> Vec<Task<Result<(), String>>> {
    save_changed_files_in(app, None)
}

/// Starts saving only the changed files among `paths`, for Save Selected Items (BUILDCONFIG-052), and for a feature that is about to change one of them
/// (FILEOP-094). Each returned task ends as [`ChangedFileSaver`] says.
pub fn save_changed_files_only(app: &mut App, paths: &[PathBuf]) -> Vec<Task<Result<(), String>>> {
    save_changed_files_in(app, Some(paths))
}

/// Starts saving the changed files of every feature that are in `only`, or all when it is `None`. Exiting waits for them as for documents (EXITING-013).
fn save_changed_files_in(app: &mut App, only: Option<&[PathBuf]>) -> Vec<Task<Result<(), String>>> {
    let hooks: Vec<ChangedFilesHook> = app.try_global::<ChangedFiles>().map_or_default(|changed| changed.hooks.clone());
    let mut tasks = Vec::new();
    for hook in hooks {
        if let Some(saving) = (hook.save)(app, only) {
            let under_way = DocumentEntry::saves(app).begin();
            tasks.push(app.spawn(async move |_| {
                let outcome = saving.await;
                drop(under_way);
                outcome
            }));
        }
    }
    tasks
}

#[cfg(test)]
#[path = "../tests/unit/changed_files.rs"]
mod tests;
