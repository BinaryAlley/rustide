//! Choosing a quick action (QUICKACT-018, QUICKACT-028): asking for its changes and handing them on.

use std::{rc::Rc, str::FromStr};

use gpui::{App, AsyncApp, Context, WeakEntity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_language::{
    ChangedFile, LanguageServiceError, QuickAction, QuickActionChanges, QuickActionId, QuickActionList, QuickActionListId, QuickActionObstacle,
};
use rustide_user_interface::CommandDispatcher;

use crate::{
    AGENT_OPERATION_NOTE, EditorView,
    completion_commands::PATH_PARAMETER,
    editor_commands::target_editor,
    quick_actions::{AskedActions, WaitingCommand},
};

/// Applies a quick action.
pub(crate) const APPLY_QUICK_ACTION: CommandId = CommandId::new("edit.apply-quick-action");

/// What is said when the code has moved on since the action was offered.
const DOES_NOT_FIT: &str = "This action does not fit the code any more.";

/// The input of [`APPLY_QUICK_ACTION`].
const APPLY_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "list",
        description: "The number of the list that offers the action, as the state quickActions of the document gives it.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "action",
        description: "The number of the action in that list, which may be one of a submenu.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// What tells an action apart in another list for the same place (QUICKACT-028).
#[derive(Debug, Clone)]
struct ChosenAction {
    /// The list that offered it.
    list: QuickActionListId,
    /// The action.
    action: QuickAction,
    /// The place that it was offered for.
    place: AskedActions,
}

impl ChosenAction {
    /// Returns whether `other` is the same action.
    fn is_same_as(&self, other: &QuickAction) -> bool {
        let id_of = |action: &QuickAction| action.diagnostic.as_ref().map(|diagnostic| diagnostic.id.clone());
        self.action.title == other.title && self.action.kind == other.kind && id_of(&self.action) == id_of(other) && other.children.is_empty()
    }

    /// Returns the same action in `list`, or `None` when it is not offered any more.
    fn find_in(self, list: &QuickActionList) -> Option<Self> {
        let action = with_submenus(&list.actions).into_iter().find(|action| self.is_same_as(action))?.clone();
        Some(Self { list: list.id, action, ..self })
    }
}

/// Returns `actions` and those of their submenus, in order.
fn with_submenus(actions: &[QuickAction]) -> Vec<&QuickAction> {
    actions.iter().flat_map(|action| [vec![action], with_submenus(&action.children)].concat()).collect()
}

/// Registers [`APPLY_QUICK_ACTION`].
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_apply_quick_action(app: &mut App) -> Result<(), CommandError> {
    let apply = Command::new(APPLY_QUICK_ACTION, "Apply Quick Action").with_parameters(APPLY_PARAMETERS).with_result_note(AGENT_OPERATION_NOTE);
    let run = |arguments: &CommandArguments, run_app: &mut App| {
        let list = QuickActionListId::new(number(arguments, "list")?);
        let action = QuickActionId::new(number(arguments, "action")?);
        target_editor(arguments.get("path"), run_app)?.update(run_app, |view, context| view.apply_quick_action(list, action, context))
    };
    CommandDispatcher::register_maybe_starting(app, apply, Rc::new(run))
}

/// Returns the number that the argument `name` gives, or why it is none.
fn number<T: FromStr>(arguments: &CommandArguments, name: &str) -> Result<T, String> {
    let value = arguments.get(name).ok_or_else(|| format!("The command needs {name}."))?;
    value.parse().map_err(|_| format!("{name} must be a whole number, not \"{value}\"."))
}

/// Applies the changes that the action called `title` makes to `files`.
///
/// # Errors
///
/// Returns why nothing was changed. Until one change can cover several documents, that is always so.
fn apply_changed_files(title: &str, files: &[ChangedFile], _app: &mut App) -> Result<(), String> {
    let files = if files.len() == 1 { "1 file".to_owned() } else { format!("{} files", files.len()) };
    Err(format!("\"{title}\" would change {files}. Rustide cannot apply quick actions yet, so nothing was changed."))
}

/// Returns what is said about the action called `title` whose changes could not be found because of `error`.
fn failure_message(title: &str, error: &LanguageServiceError) -> String {
    format!("\"{title}\" cannot be applied: {error}.")
}

/// Returns what is said about the action called `title` that cannot be applied because of `obstacle`.
fn obstacle_message(title: &str, obstacle: QuickActionObstacle) -> String {
    match obstacle {
        QuickActionObstacle::Files => format!("\"{title}\" would create, move or delete files, which quick actions cannot do yet."),
        QuickActionObstacle::Project => format!("\"{title}\" would change a project, which quick actions cannot do yet."),
        QuickActionObstacle::Other => format!("\"{title}\" would do more than change code, which quick actions cannot do yet."),
        QuickActionObstacle::TooMany => format!("\"{title}\" would change too much at once."),
    }
}

impl EditorView {
    /// Asks for the changes of `action` in `list`, in place of any earlier request, and applies them. Returns the number of the operation that an agent reads
    /// the end of, when one has started.
    fn apply_quick_action(&mut self, list: QuickActionListId, action: QuickActionId, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.check_quick_actions(context)?;
        let (place, offered) = self.offered_actions(context).filter(|(_, offered)| offered.id == list).ok_or_else(|| DOES_NOT_FIT.to_owned())?;
        let action = offered.action(action).ok_or_else(|| "The list does not have this action.".to_owned())?.clone();
        if !action.children.is_empty() {
            return Err(format!("\"{}\" only opens a submenu. Choose one of its actions.", action.title));
        }
        self.give_up_quick_actions("Another quick action was chosen.", context);
        let command = WaitingCommand::start(context);
        let operation = command.operation();
        let chosen = ChosenAction { list, action, place };
        let task = context.spawn(async move |view, task_context| {
            let outcome = change_code(&view, chosen, task_context).await;
            if let Err(error) = view.update(task_context, |this, update_context| this.end_application(outcome, update_context)) {
                tracing::debug!(%error, "an editor closed before its quick action was applied");
            }
        });
        self.quick_actions.applied = Some((command, task));
        context.notify();
        Ok(operation)
    }

    /// Tells how the chosen action ended.
    fn end_application(&mut self, outcome: Result<(), String>, context: &mut Context<'_, Self>) {
        if let Some((command, _)) = self.quick_actions.applied.take() {
            command.end(outcome, context);
        }
        context.notify();
    }
}

/// Asks for the changes of `chosen` in the editor `view` and applies them. When the language service has forgotten its list, it is asked for another one, once,
/// and for the same action in there (QUICKACT-028).
async fn change_code(view: &WeakEntity<EditorView>, chosen: ChosenAction, context: &mut AsyncApp) -> Result<(), String> {
    let title = chosen.action.title.clone();
    let mut changes = ask_for_changes(view, &chosen, context).await?;
    if changes == QuickActionChanges::Expired {
        let place = chosen.place.clone();
        let request = view.update(context, |this, _| this.request_actions(&place)).ok().flatten().ok_or_else(|| DOES_NOT_FIT.to_owned())?;
        let list = request.await.map_err(|error| failure_message(&title, &error))?;
        let again = chosen.find_in(&list).ok_or_else(|| DOES_NOT_FIT.to_owned())?;
        changes = ask_for_changes(view, &again, context).await?;
    }
    match changes {
        QuickActionChanges::Files(files) => context.update(|app| apply_changed_files(&title, &files, app)),
        QuickActionChanges::Nothing => Err(format!("\"{title}\" changes nothing here.")),
        QuickActionChanges::NotPossible(obstacle) => Err(obstacle_message(&title, obstacle)),
        QuickActionChanges::Expired => Err(DOES_NOT_FIT.to_owned()),
    }
}

/// Returns the changes of `chosen`, for the text of the editor `view` that it was offered for.
async fn ask_for_changes(view: &WeakEntity<EditorView>, chosen: &ChosenAction, context: &mut AsyncApp) -> Result<QuickActionChanges, String> {
    let request = view.update(context, |this, _| {
        let snapshot = this.model().map(rustide_editor::EditorModel::snapshot).filter(|snapshot| snapshot.version() == chosen.place.version())?;
        Some(this.language_document()?.quick_action_changes(&snapshot, chosen.list, chosen.action.id))
    });
    let request = request.ok().flatten().ok_or_else(|| DOES_NOT_FIT.to_owned())?;
    request.await.map_err(|error| failure_message(&chosen.action.title, &error))
}
