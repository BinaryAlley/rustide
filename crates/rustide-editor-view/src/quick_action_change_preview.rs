//! Opening the dialog Preview Changes for a quick action (QUICKACT-011).

use std::{
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gpui::{App, AsyncApp, Context, WeakEntity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOrigin};
use rustide_language::{ChangedFile, QuickActionChanges, QuickActionId, QuickActionListId};
use rustide_platform::PathDestination;
use rustide_user_interface::{AgentConnections, CommandDispatcher, FileAccess, SystemEncoding, TextByReader};

use crate::{
    AGENT_OPERATION_NOTE, EditorView,
    change_preview::PreviewedFile,
    editor_commands::target_editor,
    previewed_changes::PreviewedChanges,
    quick_action_application::{APPLY_PARAMETERS, ChosenAction, does_not_fit, find_changed_files, given_up, nothing_message, number},
};

/// Opens the dialog Preview Changes for a quick action.
pub(crate) const PREVIEW_QUICK_ACTION_CHANGES: CommandId = CommandId::new("edit.preview-quick-action-changes");

/// Sets its flag when it is dropped, which ends the work in the background that nobody waits for any more.
struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Registers [`PREVIEW_QUICK_ACTION_CHANGES`]. It only shows something, and the dialog keeps its limits for whoever reads it, so agents need no permission.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_preview_quick_action_changes(app: &mut App) -> Result<(), CommandError> {
    let preview =
        Command::new(PREVIEW_QUICK_ACTION_CHANGES, "Preview Changes of Quick Action").with_parameters(APPLY_PARAMETERS).with_result_note(AGENT_OPERATION_NOTE);
    let run = |arguments: &CommandArguments, run_app: &mut App| {
        let list = QuickActionListId::new(number(arguments, "list")?);
        let action = QuickActionId::new(number(arguments, "action")?);
        let editor = target_editor(arguments.get("path"), run_app)?;
        PreviewedChanges::check_can_open(run_app)?;
        editor.update(run_app, |view, context| view.preview_changes(list, action, context))
    };
    CommandDispatcher::register_maybe_starting(app, preview, Rc::new(run))
}

impl EditorView {
    /// Closes the menu and opens the dialog for `action` in `list`, once its changes are known. Returns the number of the operation that an agent reads the end
    /// of, when one has started.
    fn preview_changes(&mut self, list: QuickActionListId, action: QuickActionId, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let (chosen, known) = self.choose_action(list, action, context)?;
        self.quick_actions.close_menu();
        Ok(self.wait_for_action(context, async move |view, task_context| open_preview(view, chosen, known, task_context).await))
    }

    /// Makes the changes to `files` that the dialog has shown for `chosen`, on behalf of whoever wants that now, as choosing the action does (QUICKACT-012).
    fn apply_previewed(&mut self, chosen: ChosenAction, files: Vec<ChangedFile>, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.check_quick_actions(context)?;
        self.check_not_changing()?;
        self.give_up_quick_actions("Another quick action was chosen.", context);
        let chosen = ChosenAction { origin: CommandDispatcher::origin(context), ..chosen };
        Ok(self.apply_known_changes(chosen, QuickActionChanges::Files(files), context))
    }
}

/// Returns what an agent is told about the preview of the action called `title` that changes a file which it may not use, whatever became of the preview.
fn withheld(title: &str) -> String {
    format!("\"{title}\" changes a file that you may not use, so you are not told whether its preview is on the screen.")
}

/// Returns whether one of the files at `paths` is closed to `origin`, links resolved first. No file is read for that.
async fn is_any_closed(paths: Vec<PathBuf>, origin: CommandOrigin, context: &AsyncApp) -> bool {
    let access = context.update(|app| FileAccess::of(app, origin));
    if access.is_unrestricted() {
        return false;
    }
    let looking = context.background_executor().spawn(async move {
        let followed = access.with_followed_folders();
        paths.iter().any(|path| followed.follow_in_folders(path).is_err())
    });
    looking.await
}

/// Returns `text`, which can tell something of the files at `paths`, with [`withheld`] in its place for an agent that may not use each of them. Where they lead
/// is looked up in the background.
async fn kept_from_agents(text: String, title: &str, paths: Vec<PathBuf>, context: &AsyncApp) -> TextByReader {
    let named = paths.clone();
    let looking = context.background_executor().spawn(async move {
        // The names alone decide about all others.
        named
            .iter()
            .map(|path| (PathDestination::by_name(path), PathDestination::of(path)))
            .filter(|(name, place)| name != place)
            .map(|(_, place)| place)
            .collect()
    });
    let places: Vec<PathDestination> = looking.await;
    let kept = TextByReader::new(text).or_without(paths, withheld(title));
    places.into_iter().fold(kept, |known, place| known.or_without_place(place, withheld(title)))
}

/// Finds out what `chosen` changes for the editor `view`, unless that is `known`, and opens the dialog with it. For an agent that may not use one of the files
/// this ends in the same way whether the dialog opens or not, so that it does not learn whether the file is there and what it has (QUICKACT-011).
///
/// # Errors
///
/// Returns why no dialog opens, or that the agent is not told.
async fn open_preview(
    view: &WeakEntity<EditorView>,
    chosen: ChosenAction,
    known: Option<QuickActionChanges>,
    context: &mut AsyncApp,
) -> Result<(), TextByReader> {
    let (chosen, files) = find_changed_files(view, chosen, known, context).await?;
    let (title, origin) = (chosen.action.title.clone(), chosen.origin);
    let paths = files.iter().map(|file| file.path.clone()).collect();
    let is_closed = is_any_closed(paths, origin, context).await;
    let outcome = show_changes(view, chosen, files, context).await;
    if !is_closed {
        return outcome;
    }
    context.update(|app| CommandDispatcher::run_for(app, origin, PreviewedChanges::withhold));
    let seen =
        outcome.map_or_else(|reason| reason.text().to_owned(), |()| format!("\"{title}\" is in the dialog Preview Changes, which is closed to the agent."));
    Err(TextByReader::new(seen).or_for_agents(withheld(&title)))
}

/// Opens the dialog with what `chosen` makes of `files`.
///
/// # Errors
///
/// Returns why no dialog opens.
async fn show_changes(view: &WeakEntity<EditorView>, chosen: ChosenAction, files: Vec<ChangedFile>, context: &mut AsyncApp) -> Result<(), TextByReader> {
    let title = chosen.action.title.clone();
    let paths: Vec<PathBuf> = files.iter().map(|file| file.path.clone()).collect();
    let prepared = view.update(context, |this, app| (this.files_to_preview(&files, app), SystemEncoding::detection(app)));
    let (to_preview, detection) = prepared.map_err(|_| does_not_fit())?;
    let is_stopped = Arc::new(AtomicBool::new(false));
    // The task that waits here is dropped when the user gives this up.
    let _stop = StopOnDrop(Arc::clone(&is_stopped));
    let working = context.background_executor().spawn(async move { PreviewedFile::try_new_all(to_preview, detection, &is_stopped) });
    let previewed = match working.await {
        Ok(previewed) => previewed.ok_or_else(does_not_fit)?,
        Err(reason) => return Err(kept_from_agents(format!("\"{title}\" cannot be shown: {reason}."), &title, paths, context).await),
    };
    if previewed.is_empty() {
        return Err(kept_from_agents(nothing_message(&title), &title, paths, context).await);
    }
    let has_same_text = view.read_with(context, |this, _| this.model().is_some_and(|model| model.version() == chosen.place.version()));
    if !has_same_text.unwrap_or_default() {
        return Err(does_not_fit());
    }
    let (applying, origin) = (view.clone(), chosen.origin);
    let make = Box::new(move |app: &mut App| {
        let applied = applying.update(app, |this, view_context| this.apply_previewed(chosen, files, view_context));
        applied.map_err(|_| "The document of this change is not open any more.".to_owned())?
    });
    context.update(|app| {
        // Also when MCP was switched off meanwhile, which ends every connection.
        if AgentConnections::has_ended(app, origin) {
            return Err(given_up(&title));
        }
        let opened = CommandDispatcher::run_for(app, origin, |origin_app| PreviewedChanges::open(title.into(), previewed, make, origin_app));
        opened.map_err(TextByReader::new)
    })
}
