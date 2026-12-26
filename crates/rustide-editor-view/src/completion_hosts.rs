//! Completion lists outside the editor: [`register_completion_host`].

use std::rc::Rc;

use gpui::{App, Global};
use rustide_commands::{CommandArguments, CommandOrigin};
use rustide_user_interface::CommandDispatcher;

use crate::completion_commands::CompletionAction;

/// The key context that a view outside the editor adds to its own while it has a list open, so that the keys of the list's commands work there.
pub const HOSTED_LIST_KEY_CONTEXT: &str = "HostedCompletionList";

/// Runs a command of the completion list, with its arguments, on the list that a view outside the editor has open, or returns `None` when it has none.
///
/// # Errors
///
/// Returns why the command could not run.
pub type CompletionHost = Rc<dyn Fn(CompletionAction, &CommandArguments, &mut App) -> Option<Result<(), String>>>;

/// The registered hosts, in the order they were registered.
#[derive(Default)]
struct CompletionHosts(Vec<CompletionHost>);

impl Global for CompletionHosts {}

/// Lets the commands `completion.*` that name no document work on the lists that `host` has open, before those of the editor.
///
/// This is how a view with a text of its own, such as the sheet of the Immediate window, has the completion list of the editor. The view keeps a
/// [`crate::ShownCompletionList`] while the list is open and draws it over its text, with [`HOSTED_LIST_KEY_CONTEXT`] among its key contexts meanwhile. The
/// list's keys and clicks then run the editor's commands, which come to `host`. A person can have only the list open that is where they type, so theirs goes
/// before the editor's. A command that an agent runs never comes to a host: what a person types there is not the agent's.
pub fn register_completion_host(app: &mut App, host: CompletionHost) {
    app.default_global::<CompletionHosts>().0.push(host);
}

/// Runs `action` with `arguments` on the first host with an open list, for a person who named no document, or returns `None` when it is for an editor, as the
/// commands are that work without a list.
pub(crate) fn run_on_host(action: CompletionAction, arguments: &CommandArguments, app: &mut App) -> Option<Result<(), String>> {
    let needs_no_list = matches!(action, CompletionAction::CompleteWord | CompletionAction::ListMembers | CompletionAction::ToggleMode);
    if needs_no_list || arguments.get("path").is_some() || matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
        return None;
    }
    let hosts = app.try_global::<CompletionHosts>().map_or_default(|hosts| hosts.0.clone());
    hosts.iter().find_map(|host| host(action, arguments, app))
}
