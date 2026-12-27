//! Reading the paths of files that a command names, and following those that an agent names, before anything is done with them (COMPARE-100, COMPARE-105).

use std::path::{Path, PathBuf};

use gpui::{AppContext as _, AsyncApp, Context, Task, WeakEntity};
use rustide_commands::CommandArguments;
use rustide_editor_view::AgentOperations;
use rustide_user_interface::{CommandDispatcher, FileAccess, StatusMessage};

use crate::{RepositoryPath, changes_rows::absolute_os_path};

/// What is said of a file whose name this computer cannot have, so that nobody can tell where it would lie.
pub(crate) const NO_SUCH_NAME: &str = "This computer cannot have a file with this name.";

/// What an agent is told when what its command acts on is gone by the time that the disk was looked at.
const CLOSED_MEANWHILE: &str = "The tab was closed meanwhile. Nothing was changed.";

/// What an agent is told of a file that it chose when another one was chosen before the disk was looked at.
pub(crate) const CHOSEN_OTHERWISE: &str = "Another file was chosen meanwhile.";

/// Returns the path of a file below the repository's top folder that `arguments` have under `path`, written as the states give it: in the quoted form when it
/// is not valid text (GITBASE-090).
///
/// # Errors
///
/// Returns that there is none.
pub(crate) fn path_argument(arguments: &CommandArguments) -> Result<RepositoryPath, String> {
    arguments.get("path").and_then(RepositoryPath::from_text).ok_or_else(|| "The path is missing or is none.".to_owned())
}

/// Returns where the file or folder at `path` below `top_folder` is on this computer, if it can have that name, after checking by the name alone that whoever
/// has `access` may use it.
///
/// # Errors
///
/// Returns why not.
pub(crate) fn check_named(top_folder: &Path, path: &RepositoryPath, access: &FileAccess) -> Result<Option<PathBuf>, String> {
    match absolute_os_path(top_folder, path) {
        Some(on_disk) => access.check(&on_disk, None).map(|()| Some(on_disk)),
        None if access.is_unrestricted() => Ok(None),
        None => Err(NO_SUCH_NAME.to_owned()),
    }
}

/// Checks in the background that `paths`, whose names were checked, lead where the agent that runs the command may use them, and then does `work` on its
/// behalf. When they do not, the agent is told so with a message, and `work` gets the refusal.
pub(crate) fn follow_then<T: 'static>(
    paths: Vec<PathBuf>,
    access: FileAccess,
    context: &Context<'_, T>,
    work: impl FnOnce(&mut T, Result<(), String>, &mut Context<'_, T>) + 'static,
) -> Task<()> {
    let origin = CommandDispatcher::origin(context);
    let checking = context.background_spawn(async move { paths.iter().try_for_each(|path| access.check_on_disk(path)) });
    context.spawn(async move |view: WeakEntity<T>, task_context: &mut AsyncApp| {
        let checked = checking.await;
        let done = task_context.update(|app| {
            CommandDispatcher::run_for(app, origin, |origin_app| {
                if let Err(refusal) = &checked {
                    StatusMessage::set(origin_app, refusal.clone());
                }
                view.update(origin_app, |this, update_context| work(this, checked, update_context))
            })
        });
        tracing::trace!(is_there = done.is_ok(), "the paths that an agent named were followed");
    })
}

/// Checks in the background that `paths`, whose names were checked, lead where the agent that runs the command may use them, and then does `work` on its
/// behalf, which gets the number of the operation and what the check said. The number is returned at once, and `editor.agent-commands` tells under it how the
/// command ended: with what `work` returns. A reason why nothing was done is a message too (COMPARE-105). Each such command counts, so a later one does not
/// take the place of this one unless `work` says so.
pub(crate) fn follow_as_operation<T: 'static>(
    paths: Vec<PathBuf>,
    access: FileAccess,
    context: &mut Context<'_, T>,
    work: impl FnOnce(&mut T, u64, Result<(), String>, &mut Context<'_, T>) -> Result<(), String> + 'static,
) -> u64 {
    let operation = AgentOperations::start(context);
    let origin = CommandDispatcher::origin(context);
    let checking = context.background_spawn(async move { paths.iter().try_for_each(|path| access.check_on_disk(path)) });
    let working = context.spawn(async move |view: WeakEntity<T>, task_context: &mut AsyncApp| {
        let checked = checking.await;
        task_context.update(|app| {
            CommandDispatcher::run_for(app, origin, |origin_app| {
                let done = view.update(origin_app, |this, update_context| work(this, operation, checked, update_context));
                let outcome = done.unwrap_or_else(|_| Err(CLOSED_MEANWHILE.to_owned()));
                if let Err(problem) = &outcome {
                    StatusMessage::set(origin_app, problem.clone());
                }
                AgentOperations::end(origin_app, operation, outcome);
            });
        });
    });
    working.detach();
    operation
}
