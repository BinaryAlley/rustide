//! The command that renames the symbol at the caret, at once when the new name is given and otherwise with the box in which it is typed
//! (specs/editor/rename.md).

use std::rc::Rc;

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Global, Task, WeakEntity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandParameter, ParameterKind};
use rustide_language::RenameTarget;
use rustide_user_interface::{CommandDispatcher, Evaluations, LanguageKnowledge, TextByReader};
use rustide_workspace::EvaluationRefusal;

use crate::{
    AGENT_OPERATION_NOTE, EditorView,
    completion_commands::PATH_PARAMETER,
    editor_commands::{KEY_CONTEXT, target_editor},
    quick_actions::WaitingCommand,
    rename_application::{AtConflicts, WantedRename, rename_symbol},
    rename_box::can_be_name,
    rename_change_preview::RenamePurpose,
    rename_options::with_kept_options,
    rename_type_file::TypeFileWish,
};

/// Renames the symbol at the caret (RENAME-001).
pub(crate) const RENAME: CommandId = CommandId::new("edit.rename");

/// What is said about a new name that cannot be one (RENAME-013).
pub(crate) const NOT_A_VALID_NAME: &str = "The new name is not a valid name.";

/// What is said while the language services do not have every project (RENAME-004).
const SOLUTION_IS_LOADING: &str = "The solution is still loading. Rename when it is there.";

/// What an agent needs to rename.
pub(crate) const AGENT_ACCESS: AgentAccess = AgentAccess::DependsOnState {
    explanation: "It needs the permission Change Closed Files when it would write a file that is not open, and Rename and Move Files when it would \
                  rename the file of a type too, which is known once the language service has answered.",
};

/// The argument of [`RENAME`] with the new name.
const NEW_NAME: &str = "newName";

/// The argument of [`RENAME`] that takes the other methods with the same name along.
pub(crate) const INCLUDE_OVERLOADS: &str = "includeOverloads";

/// The argument of [`RENAME`] that takes the name in comments along.
pub(crate) const INCLUDE_COMMENTS: &str = "includeComments";

/// The argument of [`RENAME`] that takes the name in strings along.
pub(crate) const INCLUDE_STRINGS: &str = "includeStrings";

/// The argument of [`RENAME`] that renames the file of a type with it.
pub(crate) const RENAME_FILE: &str = "renameFile";

/// The most UTF-16 code units that a new name may have (RENAME-028).
pub(crate) const MAXIMUM_NAME_LENGTH: usize = 512;

/// The input of [`RENAME`] (RENAME-023).
const PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    optional(NEW_NAME, "The new name of the symbol at the caret. Without it the box opens in which it is typed."),
    optional(INCLUDE_OVERLOADS, "Whether the other methods with the same name are renamed too: true or false, which it is when left out."),
    optional(INCLUDE_COMMENTS, "Whether the name is replaced in comments too: true or false, which it is when left out."),
    optional(INCLUDE_STRINGS, "Whether the name is replaced in strings too: true or false, which it is when left out."),
    optional(
        RENAME_FILE,
        "Whether the file of a type is renamed with it: true or false. When left out it is renamed if it has the name of the type and can have the new one. With true and a newName nothing is renamed when the file cannot be.",
    ),
];

/// Returns the parameter `name` of a command that can be left out.
pub(crate) const fn optional(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: false }
}

/// A rename that is under way in an editor.
#[derive(Debug)]
pub(crate) struct RunningRename {
    /// The command that renames.
    command: WaitingCommand,
    /// What it is worked out for.
    purpose: RenamePurpose,
    /// Whether its changes are being made. They are not given up for another rename then.
    is_changing: bool,
    /// Asks for the places and the changes, and makes these. Dropping it cancels the requests, or gives the changes up.
    _task: Task<()>,
}

/// The editor that started the last rename. The whole window has one under way at a time (RENAME-033).
struct RenamingEditor(WeakEntity<EditorView>);

impl Global for RenamingEditor {}

/// Registers [`RENAME`].
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_rename(app: &mut App) -> Result<(), CommandError> {
    let rename = Command::new(RENAME, "Rename...")
        .with_shortcut("F2")
        .with_shortcut_context(KEY_CONTEXT)
        .with_icon("rename")
        .with_parameters(PARAMETERS)
        .with_result_note(AGENT_OPERATION_NOTE)
        .with_agent_access(AGENT_ACCESS);
    let can_rename = |asked_app: &App| target_editor(None, asked_app).is_ok_and(|editor| editor.read(asked_app).can_rename());
    CommandDispatcher::set_enablement(app, RENAME, Rc::new(can_rename));
    // Which files it changes is only known later. `rename_symbol` asks for the permission then.
    CommandDispatcher::set_agent_needs(app, RENAME, Rc::new(|_, _| Ok(Vec::new())));
    let run = |arguments: &CommandArguments, run_app: &mut App| {
        let editor = target_editor(arguments.get(PATH_PARAMETER.name), run_app)?;
        run_app.update_entity(&editor, |view, context| view.start_rename(arguments, context))
    };
    CommandDispatcher::register_maybe_starting(app, rename, Rc::new(run))
}

/// Returns the editor that started the last rename of the window, while it is there.
pub(crate) fn renaming_editor(app: &App) -> Option<Entity<EditorView>> {
    app.try_global::<RenamingEditor>()?.0.upgrade()
}

/// Gives up the rename that a person has open in another editor than the one of `context`, which has just got the keyboard (RENAME-035).
pub(crate) fn give_up_rename_elsewhere(context: &mut Context<'_, EditorView>) {
    let Some(other) = renaming_editor(context).filter(|editor| *editor != context.entity()) else { return };
    // This happens while the editor is drawn, when no other one can be changed.
    context.defer(move |app| {
        other.update(app, |view, other_context| {
            if view.is_rename_in_use() && !view.is_rename_changing() {
                view.give_up_rename("The keyboard went to another text.", other_context);
                other_context.notify();
            }
        });
    });
}

/// Checks that the language services have every project of the solution, so that no use of a name is missed (RENAME-004).
///
/// # Errors
///
/// Returns that it is loading, or that it is loaded only once a person goes on.
pub(crate) fn check_solution(app: &App) -> Result<(), String> {
    if LanguageKnowledge::waits_for_person(app) {
        return Err(Evaluations::refusal_text(EvaluationRefusal::Waits));
    }
    if LanguageKnowledge::lacks_solution(app) { Err(SOLUTION_IS_LOADING.to_owned()) } else { Ok(()) }
}

/// Returns the name that `text` gives: without the white space around it and without the sign that lets a keyword be a name (RENAME-013, RENAME-014).
pub(crate) fn bare_name(text: &str) -> &str {
    let given = text.trim();
    given.strip_prefix('@').unwrap_or(given)
}

/// Returns the name that `given`, an argument, means.
///
/// # Errors
///
/// Returns that it is no name. Whether another one is valid only the language knows.
fn new_name(given: &str) -> Result<String, String> {
    let name = bare_name(given);
    if name.is_empty() || !can_be_name(name) {
        return Err(NOT_A_VALID_NAME.to_owned());
    }
    Ok(name.to_owned())
}

/// Returns whether the argument `name` is `true`; it is not when it is left out.
///
/// # Errors
///
/// Returns that it is neither `true` nor `false`.
fn is_on(arguments: &CommandArguments, name: &str) -> Result<bool, String> {
    switch(arguments, name).map(Option::unwrap_or_default)
}

/// Returns what the argument `name` switches something to, or `None` when it is left out.
///
/// # Errors
///
/// Returns that it is neither `true` nor `false`.
pub(crate) fn switch(arguments: &CommandArguments, name: &str) -> Result<Option<bool>, String> {
    match arguments.get(name) {
        None => Ok(None),
        Some("false") => Ok(Some(false)),
        Some("true") => Ok(Some(true)),
        Some(other) => Err(format!("{name} must be true or false, not \"{other}\".")),
    }
}

impl EditorView {
    /// Starts to rename the symbol at the caret as `arguments` say, in place of a rename that is under way in the window, or opens the box when they have no
    /// new name. Returns the number of the operation that an agent reads the end of, if any.
    ///
    /// # Errors
    ///
    /// Returns why it cannot start.
    fn start_rename(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let model = self.model_to_change(context)?;
        let (snapshot, position) = (model.snapshot(), model.selection().head);
        if !self.can_rename() {
            return Err("There is nothing to rename in this file.".to_owned());
        }
        let rename_file = switch(arguments, RENAME_FILE)?;
        check_solution(context)?;
        let target = RenameTarget {
            position,
            has_overloads: is_on(arguments, INCLUDE_OVERLOADS)?,
            has_comments: is_on(arguments, INCLUDE_COMMENTS)?,
            has_strings: is_on(arguments, INCLUDE_STRINGS)?,
        };
        let origin = CommandDispatcher::origin(context);
        let Some(given) = arguments.get(NEW_NAME) else {
            let begun = if origin == CommandOrigin::User { with_kept_options(target, arguments, context) } else { target };
            return self.open_rename_box(begun, rename_file.unwrap_or(true), context);
        };
        let type_file = match rename_file {
            None => TypeFileWish::WhereItCan,
            Some(true) => TypeFileWish::Always,
            Some(false) => TypeFileWish::Leave,
        };
        let wanted = WantedRename { snapshot, target, new_name: new_name(given)?, type_file, origin, at_conflicts: AtConflicts::Stop };
        self.take_over_rename(context)?;
        let command = WaitingCommand::start(context);
        let operation = command.operation();
        let work = async move |view, task_context: &mut AsyncApp| rename_symbol(&view, wanted, task_context).await;
        self.run_rename(command, RenamePurpose::Apply, work, context);
        Ok(operation)
    }

    /// Returns `reason`, for which a rename fails, without a word for an agent that may not use the file: every reason can have one of the file in it, such as
    /// the name of the symbol (RENAME-034).
    pub(crate) fn rename_reason(&self, reason: TextByReader) -> TextByReader {
        reason.first_without(vec![self.file_path().to_path_buf()], "Nothing was renamed.")
    }

    /// Lets `work` rename, or show what that would change, as `purpose` says, for `command`, which ends with it. An open box closes after a rename and stays
    /// after a preview.
    pub(crate) fn run_rename(
        &mut self,
        command: WaitingCommand,
        purpose: RenamePurpose,
        work: impl AsyncFnOnce(WeakEntity<Self>, &mut AsyncApp) -> Result<(), TextByReader> + 'static,
        context: &mut Context<'_, Self>,
    ) {
        let task = context.spawn(async move |view, task_context| {
            let outcome = work(view.clone(), task_context).await;
            let ended = view.update(task_context, |this, update_context| {
                let is_done = outcome.is_ok();
                if let Some(running) = this.take_running_rename() {
                    running.end(outcome.map_err(|reason| this.rename_reason(reason)), update_context);
                }
                if purpose == RenamePurpose::Apply || !is_done {
                    this.rename_ended(is_done, update_context);
                }
            });
            if let Err(error) = ended {
                tracing::debug!(%error, "an editor closed before its rename had ended");
            }
        });
        self.rename = Some(RunningRename { command, purpose, is_changing: false, _task: task });
    }

    /// Returns what the rename that is under way in this editor is worked out for, if there is one.
    pub(crate) fn rename_purpose(&self) -> Option<RenamePurpose> {
        self.rename.as_ref().map(|running| running.purpose)
    }

    /// Returns whether a rename is under way in this editor that changes files, from the first question on.
    pub(crate) fn is_rename_being_made(&self) -> bool {
        self.rename_purpose() == Some(RenamePurpose::Apply)
    }

    /// Stops the rename that is under way in this editor and returns its command, which has not ended yet.
    pub(crate) fn take_running_rename(&mut self) -> Option<WaitingCommand> {
        self.rename.take().map(|running| running.command)
    }

    /// Returns whether the changes of a rename are being made.
    pub(crate) fn is_rename_changing(&self) -> bool {
        self.rename.as_ref().is_some_and(|running| running.is_changing)
    }

    /// Gives up the rename that is under way in the window, and notes that the one of the window is this editor's from now on (RENAME-033).
    ///
    /// # Errors
    ///
    /// Returns that the changes of another rename are being made.
    pub(crate) fn take_over_rename(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let asking = context.weak_entity();
        let earlier = context.try_global::<RenamingEditor>().map(|renaming| renaming.0.clone()).filter(|other| *other != asking);
        self.replace_rename(context)?;
        if let Some(other) = earlier.and_then(|other| other.upgrade()) {
            other.update(context, |view, other_context| {
                other_context.notify();
                view.replace_rename(other_context)
            })?;
        }
        context.set_global(RenamingEditor(asking));
        Ok(())
    }

    /// Gives up the rename of this editor for another one.
    ///
    /// # Errors
    ///
    /// Returns that its changes are being made.
    fn replace_rename(&mut self, app: &mut App) -> Result<(), String> {
        if self.is_rename_changing() {
            return Err("Another rename is being made.".to_owned());
        }
        self.give_up_rename("Another rename was started.", app);
        Ok(())
    }

    /// Gives up the rename of this editor for `reason`, which an agent reads as the end of its operation, and closes the box. What was written already is put
    /// back.
    pub(crate) fn give_up_rename(&mut self, reason: &str, app: &mut App) {
        if let Some(command) = self.take_running_rename() {
            command.give_up(reason, app);
        }
        self.close_rename_box(reason, app);
    }

    /// Notes that the changes of the rename are being made.
    pub(crate) const fn mark_rename_changing(&mut self) {
        if let Some(running) = &mut self.rename {
            running.is_changing = true;
        }
    }
}
