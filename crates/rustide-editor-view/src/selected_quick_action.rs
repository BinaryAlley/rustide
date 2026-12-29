//! The [`SelectedQuickAction`] type: the action that is selected in the open menu, and finding out what it would change (QUICKACT-010, QUICKACT-026).

use std::{
    path::Path,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Task, WeakEntity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOutcome};
use rustide_language::{ChangedFile, QuickAction, QuickActionChanges, QuickActionId, QuickActionKind, QuickActionListId};
use rustide_platform::is_same_path;
use rustide_user_interface::{CommandDispatcher, FileAccess, MenuPopup, MenuSide, SystemEncoding, main_document_well};
use rustide_workspace::Severity;
use serde_json::{Value, json};

use crate::{
    EditorView,
    editor_commands::target_editor,
    editor_view::report,
    language_support::classifier_for,
    quick_action_application::{APPLY_PARAMETERS, ChosenAction, DOES_NOT_FIT, ask_for_changes, file_edits, nothing_message, number, obstacle_message},
    quick_action_change_preview::PREVIEW_QUICK_ACTION_CHANGES,
    quick_action_help::OPEN_QUICK_ACTION_HELP,
    quick_action_preview::{FileToPreview, QuickActionPreview},
    quick_action_preview_box::{OpenLink, PreviewHeading, PreviewLinks, QuickActionPreviewBox, preview_element},
    quick_actions::AskedActions,
};

/// Selects the row of a quick action in the open menu.
const SELECT_QUICK_ACTION: CommandId = CommandId::new("edit.select-quick-action");

/// How long a row must be selected before its changes are asked for (QUICKACT-010).
const REST_TIME: Duration = Duration::from_millis(200);

/// The action whose row is selected in the open menu. Dropping it cancels what it waits for.
#[derive(Debug)]
pub(crate) struct SelectedQuickAction {
    /// The list with the action.
    list: QuickActionListId,
    /// The action.
    action: QuickActionId,
    /// The place that it is offered for.
    place: AskedActions,
    /// What it changes, once that is known.
    changes: Option<QuickActionChanges>,
    /// The preview, while it is on the screen.
    shown: Option<Arc<QuickActionPreview>>,
    /// Set when nobody needs the preview any more, which ends the work in the background.
    is_stopped: Arc<AtomicBool>,
    /// Asks for the changes and works out the preview.
    _task: Task<()>,
}

impl Drop for SelectedQuickAction {
    fn drop(&mut self) {
        self.is_stopped.store(true, Ordering::Relaxed);
    }
}

impl SelectedQuickAction {
    /// Returns the action.
    pub(crate) const fn action(&self) -> QuickActionId {
        self.action
    }

    /// Returns what the action `action` of `list` changes at `place`, when that was asked for here and is known (QUICKACT-026).
    pub(crate) fn take_changes(&mut self, list: QuickActionListId, action: QuickActionId, place: &AskedActions) -> Option<QuickActionChanges> {
        if self.list == list && self.action == action && self.place == *place { self.changes.take() } else { None }
    }

    /// Returns the preview that is on the screen for automation, or `None` when there is none or whoever asks may not see all of its files (QUICKACT-018,
    /// QUICKACT-030).
    pub(crate) fn state(&self, app: &App) -> Option<Value> {
        let mut state = self.shown.as_ref()?.state(&FileAccess::now(app))?;
        state.as_object_mut()?.insert("action".to_owned(), json!(self.action.get()));
        Some(state)
    }
}

/// Registers [`SELECT_QUICK_ACTION`]. It only shows something, and a preview keeps its limits for whoever reads it, so agents need no permission.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_select_quick_action(app: &mut App) -> Result<(), CommandError> {
    let select = Command::new(SELECT_QUICK_ACTION, "Select Quick Action").with_parameters(APPLY_PARAMETERS).with_agent_access(AgentAccess::Harmless);
    let run = |arguments: &CommandArguments, run_app: &mut App| {
        let list = QuickActionListId::new(number(arguments, "list")?);
        let action = QuickActionId::new(number(arguments, "action")?);
        target_editor(arguments.get("path"), run_app)?.update(run_app, |view, context| view.select_quick_action(list, action, context))
    };
    CommandDispatcher::register(app, select, Some(Rc::new(run)))
}

impl EditorView {
    /// Selects the row of `action` in the open menu, which has the list `list` (QUICKACT-018). The menu tells this editor so, as for the keys and the pointer.
    fn select_quick_action(&self, list: QuickActionListId, action: QuickActionId, context: &mut Context<'_, Self>) -> Result<(), String> {
        let shown = self.quick_actions.menu.as_ref().ok_or_else(|| "The menu of the quick actions is not open.".to_owned())?;
        if shown.id != list {
            return Err(DOES_NOT_FIT.to_owned());
        }
        shown.action(action).ok_or_else(|| "The list does not have this action.".to_owned())?;
        if let Some(message) = self.impossible_actions(list).get(&action) {
            return Err(message.clone());
        }
        let open = self.quick_action_popup.as_ref().filter(|open| open.list == list);
        let popup = open.map(|open| open.popup.clone()).ok_or_else(|| "The menu of the quick actions is not on the screen yet.".to_owned())?;
        let wanted = action.get().to_string();
        let is_selected =
            popup.update(context, |menu, menu_context| menu.select_row(|arguments| arguments.get("action") == Some(wanted.as_str()), menu_context));
        if is_selected { Ok(()) } else { Err("The menu does not have a row for this action.".to_owned()) }
    }

    /// Takes note of the row that is selected in `popup`, the open menu with the list `list`. When it is another one than before, what was asked for that is
    /// given up, and once it has been selected for a moment its changes are asked for.
    pub(crate) fn follow_selected_action(&mut self, list: QuickActionListId, popup: &Entity<MenuPopup>, context: &mut Context<'_, Self>) {
        let selected = popup.read(context).selected_arguments().and_then(|arguments| arguments.get("action")?.parse().ok()).map(QuickActionId::new);
        if self.quick_actions.selected.as_ref().map(SelectedQuickAction::action) != selected {
            // What was asked for the row before is given up first.
            self.quick_actions.selected = None;
            self.quick_actions.selected = selected.and_then(|action| self.select_action(list, action, popup.downgrade(), context));
        }
    }

    /// Begins to find out what `action` of `list`, which is selected in `popup`, would change. Returns `None` when that is of no use.
    fn select_action(
        &self,
        list: QuickActionListId,
        action: QuickActionId,
        popup: WeakEntity<MenuPopup>,
        context: &Context<'_, Self>,
    ) -> Option<SelectedQuickAction> {
        let (place, offered) = self.offered_actions(list, context)?;
        let found = offered.action(action).filter(|found| found.children.is_empty() && !self.impossible_actions(list).contains_key(&action))?.clone();
        let chosen = ChosenAction { list, action: found, place: place.clone(), origin: CommandDispatcher::origin(context), new_name: None };
        let is_stopped = Arc::new(AtomicBool::new(false));
        let (stopped, resting) = (Arc::clone(&is_stopped), context.background_executor().timer(REST_TIME));
        let task = context.spawn(async move |view, task_context| {
            resting.await;
            match ask_for_changes(&view, &chosen, task_context).await {
                Ok(changes) => show_changes(&view, &popup, &chosen, changes, stopped, task_context).await,
                Err(reason) => tracing::debug!(reason = reason.text(), "a quick action has no preview"),
            }
        });
        Some(SelectedQuickAction { list, action, place, changes: None, shown: None, is_stopped, _task: task })
    }

    /// Returns `files` with what their preview needs: the texts of those that are open and what gives them colors, the one of this editor first.
    pub(crate) fn files_to_preview(&self, files: &[ChangedFile], app: &App) -> Vec<FileToPreview> {
        let own_path = self.file_path();
        let open_text = |path: &Path| {
            if is_same_path(path, own_path) {
                return self.model().map(rustide_editor::EditorModel::snapshot);
            }
            main_document_well(app).and_then(|documents| documents.read(app).find(path)?.text_snapshot(app))
        };
        let mut ordered: Vec<&ChangedFile> = files.iter().collect();
        ordered.sort_by_key(|file| !is_same_path(&file.path, own_path));
        ordered
            .into_iter()
            .map(|file| FileToPreview { open_text: open_text(&file.path), classifier: classifier_for(app, &file.path), edits: file_edits(file.clone()) })
            .collect()
    }

    /// Returns what stands above the preview of `action`: nothing for one that fixes neither an error nor a warning (QUICKACT-010).
    fn preview_heading(&self, action: &QuickAction) -> Option<PreviewHeading> {
        let severity = match action.kind {
            QuickActionKind::Error => Severity::Error,
            QuickActionKind::Warning => Severity::Warning,
            QuickActionKind::Suggestion | QuickActionKind::Refactoring => return None,
        };
        let diagnostic = action.diagnostic.as_ref()?;
        let has_help = self.help_address(&diagnostic.id).is_some();
        Some(PreviewHeading { severity, id: diagnostic.id.clone(), message: diagnostic.message.clone(), has_help })
    }
}

/// Shows what `chosen` changes beside its row in `popup`, or disables the row when that is nothing or not possible.
async fn show_changes(
    view: &WeakEntity<EditorView>,
    popup: &WeakEntity<MenuPopup>,
    chosen: &ChosenAction,
    changes: QuickActionChanges,
    is_stopped: Arc<AtomicBool>,
    context: &mut AsyncApp,
) {
    let title = &chosen.action.title;
    let hindrance = match &changes {
        QuickActionChanges::NotPossible(obstacle) => Some(obstacle_message(title, *obstacle)),
        QuickActionChanges::Nothing => Some(nothing_message(title)),
        QuickActionChanges::Files(_) | QuickActionChanges::FilesWithNewName { .. } | QuickActionChanges::Expired => None,
    };
    if let Some(message) = hindrance {
        let rows = view.update(context, |this, _| {
            this.mark_impossible(chosen.list, chosen.action.id, message);
            this.menu_rows()
        });
        // The menu asks whether its commands are there, which reads the editor, so it is changed after that.
        if let Ok(Some(rows)) = rows
            && let Err(error) = popup.update(context, |menu, menu_context| menu.set_items(rows, menu_context))
        {
            tracing::debug!(%error, "the menu closed before one of its actions turned out not to be possible");
        }
        return;
    }
    let (QuickActionChanges::Files(files) | QuickActionChanges::FilesWithNewName { files, .. }) = &changes else { return };
    let prepared = view.update(context, |this, app| {
        let input = (this.files_to_preview(files, app), this.model()?.settings().column_layout(), SystemEncoding::detection(app));
        let looks = (this.preview_heading(&chosen.action), this.model()?.zoom(), this.path_for_commands());
        this.quick_actions.selected.as_mut()?.changes = Some(changes.clone());
        Some((input, looks))
    });
    let Ok(Some(((to_preview, layout, detection), (heading, zoom, path)))) = prepared else { return };
    let working = context.background_executor().spawn(async move { QuickActionPreview::try_new(to_preview, layout, detection, &is_stopped) });
    let preview = match working.await {
        Ok(Some(preview)) => Arc::new(preview),
        Ok(None) => return,
        Err(reason) => {
            tracing::debug!(%reason, "a quick action has no preview");
            return;
        }
    };
    let named = CommandArguments::default().with("list", chosen.list.get().to_string()).with("action", chosen.action.id.get().to_string());
    let named = path.map_or_else(|| named.clone(), |path| named.clone().with("path", path));
    let side = side_of(&preview, heading, zoom, named, context);
    let kept = view.update(context, |this, _| {
        if let Some(selected) = &mut this.quick_actions.selected {
            selected.shown = Some(preview);
        }
    });
    if kept.is_ok()
        && let Err(error) = popup.update(context, |menu, menu_context| menu.set_side(Some(side), menu_context))
    {
        tracing::debug!(%error, "the menu closed before the preview of its action was there");
    }
}

/// Returns `preview` below `heading` as what stands beside the menu. Its links run the commands that open the help and
/// the dialog Preview Changes, with the arguments `named`.
fn side_of(
    preview: &QuickActionPreview,
    heading: Option<PreviewHeading>,
    zoom: rustide_editor::ZoomLevel,
    named: CommandArguments,
    context: &mut AsyncApp,
) -> MenuSide {
    let links = PreviewLinks { open_help: opener(OPEN_QUICK_ACTION_HELP, named.clone()), open_changes: opener(PREVIEW_QUICK_ACTION_CHANGES, named) };
    let has_help = heading.as_ref().is_some_and(|shown| shown.has_help);
    let PreviewLinks { open_help, open_changes } = links.clone();
    let shown = context.new(|_| QuickActionPreviewBox::new(preview, heading, zoom, links));
    let side = MenuSide::of_links(move |largest, link, _, app| preview_element(&shown, largest, link, app));
    let side = if has_help { side.with_link(move |app| open_help(app)) } else { side };
    side.with_link(move |app| open_changes(app))
}

/// Returns what runs `command` with `arguments` for a link.
fn opener(command: CommandId, arguments: CommandArguments) -> OpenLink {
    Rc::new(move |app| {
        let arguments = arguments.clone();
        // The menu is being updated, and the command reads the editor to which it belongs.
        app.defer(move |later_app| {
            let outcome = CommandDispatcher::run(command, &arguments, later_app);
            tracing::debug!(%command, ?outcome, "a link beside the menu of the quick actions was chosen");
            if let CommandOutcome::Failed { message } = outcome {
                report(later_app, message);
            }
        });
    })
}
