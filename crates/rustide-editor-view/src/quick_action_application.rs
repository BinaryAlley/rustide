//! Choosing a quick action (QUICKACT-018, QUICKACT-028): asking for its changes and making them.

use std::{rc::Rc, str::FromStr};

use gpui::{App, AsyncApp, Context, WeakEntity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandParameter, ParameterKind};
use rustide_host_protocol::{DocumentChange, FileEdits, Utf16Offset};
use rustide_language::{
    ChangedFile, ChangedText, NewName, QuickAction, QuickActionChanges, QuickActionId, QuickActionList, QuickActionListId, QuickActionObstacle,
};
use rustide_user_interface::{AgentConnections, CommandDispatcher, GlobalActions, TextByReader};

use crate::{
    AGENT_OPERATION_NOTE, EditorView,
    completion_commands::PATH_PARAMETER,
    editor_commands::target_editor,
    quick_action_failures::{change_failure, not_applied, service_failure},
    quick_actions::{AppliedAction, AskedActions, WaitingCommand},
};

/// Applies a quick action.
pub(crate) const APPLY_QUICK_ACTION: CommandId = CommandId::new("edit.apply-quick-action");

/// What is said when the code has moved on since the action was offered.
pub(crate) const DOES_NOT_FIT: &str = "This action does not fit the code any more.";

/// The input of [`APPLY_QUICK_ACTION`] and of the other commands that are about an action.
pub(crate) const APPLY_PARAMETERS: &[CommandParameter] = &[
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
pub(crate) struct ChosenAction {
    /// The list that offered it.
    pub(crate) list: QuickActionListId,
    /// The action.
    pub(crate) action: QuickAction,
    /// The place that it was offered for.
    pub(crate) place: AskedActions,
    /// Who chose it, on whose behalf its changes are made whenever they are known (QUICKACT-030).
    pub(crate) origin: CommandOrigin,
    /// Where the name is that it makes, once its changes are known and if they have one.
    pub(crate) new_name: Option<NewName>,
}

impl ChosenAction {
    /// Returns whether `other` is the same action.
    fn is_same_as(&self, other: &QuickAction) -> bool {
        let id_of = |action: &QuickAction| action.diagnostic.as_ref().map(|diagnostic| diagnostic.id.clone());
        self.action.title == other.title && self.action.kind == other.kind && id_of(&self.action) == id_of(other) && other.children.is_empty()
    }

    /// Returns the same action in `list`, or `None` when it is not offered any more, or when more than one could be meant.
    fn find_in(self, list: &QuickActionList) -> Option<Self> {
        let mut same = with_submenus(&list.actions).into_iter().filter(|action| self.is_same_as(action));
        let action = same.next().filter(|_| same.next().is_none())?.clone();
        Some(Self { list: list.id, action, ..self })
    }
}

/// Returns `actions` and those of their submenus, in order.
pub(crate) fn with_submenus(actions: &[QuickAction]) -> Vec<&QuickAction> {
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
pub(crate) fn number<T: FromStr>(arguments: &CommandArguments, name: &str) -> Result<T, String> {
    let value = arguments.get(name).ok_or_else(|| format!("The command needs {name}."))?;
    value.parse().map_err(|_| format!("{name} must be a whole number, not \"{value}\"."))
}

/// Returns `file` as the change of several files takes it, which has the form of the answers of the language host.
pub(crate) fn file_edits(file: ChangedFile) -> FileEdits {
    let (version, text_hash) = match file.text {
        ChangedText::Open(version) => (Some(version.get()), None),
        ChangedText::Closed(hash) => (None, Some(hash)),
    };
    let edits = file.edits.into_iter().map(|edit| DocumentChange {
        start: Utf16Offset::new(edit.range.start.get()),
        end: Utf16Offset::new(edit.range.end.get()),
        text: edit.text,
    });
    FileEdits { path: file.path.to_string_lossy().into_owned(), version, text_hash, edits: edits.collect() }
}

/// Makes the changes that `chosen` makes to `files`, as one step called after it, while the editor `view` is there.
///
/// # Errors
///
/// Returns why nothing was changed.
async fn apply_changed_files(
    view: &WeakEntity<EditorView>,
    chosen: &ChosenAction,
    files: Vec<ChangedFile>,
    context: &mut AsyncApp,
) -> Result<(), TextByReader> {
    let title = &chosen.action.title;
    let changing = view.update(context, |this, app| {
        // Also when MCP was switched off meanwhile, which ends every connection.
        if AgentConnections::has_ended(app, chosen.origin) {
            return None;
        }
        if let Some(applied) = &mut this.quick_actions.applied {
            applied.is_changing = true;
        }
        let edits = files.into_iter().map(file_edits).collect();
        Some(CommandDispatcher::run_for(app, chosen.origin, |origin_app| GlobalActions::change_files(origin_app, title.clone().into(), edits)))
    });
    let changing = changing.ok().flatten().ok_or_else(|| given_up(title))?;
    match changing.await {
        Ok(()) => Ok(()),
        Err(error) => Err(change_failure(&not_applied(title), error, context).await),
    }
}

/// Returns that the action called `title` was given up.
pub(crate) fn given_up(title: &str) -> TextByReader {
    TextByReader::new(format!("\"{title}\" was given up."))
}

/// Returns [`DOES_NOT_FIT`] as everybody reads it.
pub(crate) fn does_not_fit() -> TextByReader {
    TextByReader::new(DOES_NOT_FIT)
}

/// Returns what is said about the action called `title` that changes nothing.
pub(crate) fn nothing_message(title: &str) -> String {
    format!("\"{title}\" changes nothing here.")
}

/// Returns what is said about the action called `title` that cannot be applied because of `obstacle`.
pub(crate) fn obstacle_message(title: &str, obstacle: QuickActionObstacle) -> String {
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
        let (chosen, known) = self.choose_action(list, action, context)?;
        Ok(self.wait_for_action(context, async move |view, task_context| change_code(view, chosen, known, task_context).await))
    }

    /// Applies `chosen`, which makes the changes `known` that the dialog Preview Changes has shown. The dialog has closed, so the status bar says it when that
    /// fails, whoever wanted it (QUICKACT-011). Returns the number of the operation that an agent reads the end of, if any.
    pub(crate) fn apply_known_changes(&mut self, chosen: ChosenAction, known: QuickActionChanges, context: &mut Context<'_, Self>) -> Option<u64> {
        let operation = self.wait_for_action(context, async move |view, task_context| change_code(view, chosen, Some(known), task_context).await);
        if let Some(applied) = &mut self.quick_actions.applied {
            applied.command.mark_seen();
        }
        operation
    }

    /// Checks that no changes of an action are being made.
    ///
    /// # Errors
    ///
    /// Returns that there are.
    pub(crate) fn check_not_changing(&self) -> Result<(), String> {
        if self.quick_actions.applied.as_ref().is_some_and(|applied| applied.is_changing) {
            return Err("Another quick action is being applied.".to_owned());
        }
        Ok(())
    }

    /// Returns `action` of `list` as chosen by whoever runs commands now, with its changes when its preview has got them. What was under way for another action
    /// is given up.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be chosen.
    pub(crate) fn choose_action(
        &mut self,
        list: QuickActionListId,
        action: QuickActionId,
        context: &mut Context<'_, Self>,
    ) -> Result<(ChosenAction, Option<QuickActionChanges>), String> {
        self.check_quick_actions(context)?;
        let (place, offered) = self.offered_actions(list, context).ok_or_else(|| DOES_NOT_FIT.to_owned())?;
        let action = offered.action(action).ok_or_else(|| "The list does not have this action.".to_owned())?.clone();
        if !action.children.is_empty() {
            return Err(format!("\"{}\" only opens a submenu. Choose one of its actions.", action.title));
        }
        if let Some(message) = self.impossible_actions(list).get(&action.id) {
            return Err(message.clone());
        }
        self.check_not_changing()?;
        self.give_up_quick_actions("Another quick action was chosen.", context);
        // What its preview got is used, and the request for that of another one is given up.
        let known = self.quick_actions.selected.take().and_then(|mut selected| selected.take_changes(list, action.id, &place));
        Ok((ChosenAction { list, action, place, origin: CommandDispatcher::origin(context), new_name: None }, known))
    }

    /// Lets the command that runs now go on with `work` for the chosen action, until that is done or given up. Returns the number of the operation that an
    /// agent reads the end of, if any.
    pub(crate) fn wait_for_action(
        &mut self,
        context: &mut Context<'_, Self>,
        work: impl AsyncFnOnce(&WeakEntity<Self>, &mut AsyncApp) -> Result<(), TextByReader> + 'static,
    ) -> Option<u64> {
        let command = WaitingCommand::start(context);
        let operation = command.operation();
        let task = context.spawn(async move |view, task_context| {
            let outcome = work(&view, task_context).await;
            if let Err(error) = view.update(task_context, |this, update_context| this.end_application(outcome, update_context)) {
                tracing::debug!(%error, "an editor closed before its quick action was applied");
            }
        });
        self.quick_actions.applied = Some(AppliedAction { command, is_changing: false, _task: task });
        context.notify();
        operation
    }

    /// Tells how the chosen action ended, and asks for the actions of the code as it is now.
    fn end_application(&mut self, outcome: Result<(), TextByReader>, context: &mut Context<'_, Self>) {
        if let Some(applied) = self.quick_actions.applied.take() {
            applied.command.end(outcome, context);
        }
        self.follow_quick_actions(context);
        context.notify();
    }
}

/// Asks for the changes of `chosen` in the editor `view`, unless they are `known`, makes them, and opens the box of rename at a name that they have made.
async fn change_code(
    view: &WeakEntity<EditorView>,
    chosen: ChosenAction,
    known: Option<QuickActionChanges>,
    context: &mut AsyncApp,
) -> Result<(), TextByReader> {
    let (chosen, files) = find_changed_files(view, chosen, known, context).await?;
    let made = view.read_with(context, |this, _| this.made_name(&chosen, &files)).ok().flatten();
    apply_changed_files(view, &chosen, files, context).await?;
    if let Some(made) = made
        && let Err(error) = view.update(context, |this, update_context| this.rename_made_name(made, update_context))
    {
        tracing::debug!(%error, "an editor closed before the name that its quick action made could be chosen");
    }
    Ok(())
}

/// Returns what `chosen` changes in the editor `view`, after asking for it unless that is `known`, with the action as the language service knows it now. When
/// the service has forgotten its list, it is asked for another one, once, and for the same action in there (QUICKACT-028).
///
/// # Errors
///
/// Returns why there is nothing that can be changed.
pub(crate) async fn find_changed_files(
    view: &WeakEntity<EditorView>,
    chosen: ChosenAction,
    known: Option<QuickActionChanges>,
    context: &mut AsyncApp,
) -> Result<(ChosenAction, Vec<ChangedFile>), TextByReader> {
    let (title, offered_list, offered_action) = (chosen.action.title.clone(), chosen.list, chosen.action.id);
    let mut chosen = chosen;
    let mut changes = match known {
        Some(changes) => changes,
        None => ask_for_changes(view, &chosen, context).await?,
    };
    if changes == QuickActionChanges::Expired {
        let place = chosen.place.clone();
        let request = view.update(context, |this, _| this.request_actions(&place)).ok().flatten().ok_or_else(does_not_fit)?;
        let list = request.await.map_err(|error| service_failure(&not_applied(&title), &error))?;
        chosen = chosen.find_in(&list).ok_or_else(does_not_fit)?;
        changes = ask_for_changes(view, &chosen, context).await?;
    }
    match changes {
        // The dialog Preview Changes knows the name already.
        QuickActionChanges::Files(files) => Ok((chosen, files)),
        QuickActionChanges::FilesWithNewName { files, new_name } => Ok((ChosenAction { new_name: Some(new_name), ..chosen }, files)),
        QuickActionChanges::Nothing => Err(TextByReader::new(nothing_message(&title))),
        QuickActionChanges::NotPossible(obstacle) => {
            let message = obstacle_message(&title, obstacle);
            let marking = message.clone();
            if let Err(error) = view.update(context, |this, _| this.mark_impossible(offered_list, offered_action, marking)) {
                tracing::debug!(%error, "an editor closed before it was known that its quick action is not possible");
            }
            Err(TextByReader::new(message))
        }
        QuickActionChanges::Expired => Err(does_not_fit()),
    }
}

/// Returns the changes of `chosen`, for the text of the editor `view` that it was offered for.
pub(crate) async fn ask_for_changes(view: &WeakEntity<EditorView>, chosen: &ChosenAction, context: &mut AsyncApp) -> Result<QuickActionChanges, TextByReader> {
    let request = view.update(context, |this, _| {
        let snapshot = this.model().map(rustide_editor::EditorModel::snapshot).filter(|snapshot| snapshot.version() == chosen.place.version())?;
        Some(this.language_document()?.quick_action_changes(&snapshot, chosen.list, chosen.action.id))
    });
    let request = request.ok().flatten().ok_or_else(does_not_fit)?;
    request.await.map_err(|error| service_failure(&not_applied(&chosen.action.title), &error))
}
