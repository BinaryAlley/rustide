//! The command that renames the symbol at the caret (specs/editor/rename.md). So far it needs the new name as an argument, since there is no box to type it in.

use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Global, Task, WeakEntity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_language::RenameTarget;
use rustide_user_interface::CommandDispatcher;

use crate::{
    AGENT_OPERATION_NOTE, EditorView,
    completion_commands::PATH_PARAMETER,
    editor_commands::{KEY_CONTEXT, target_editor},
    quick_actions::WaitingCommand,
    rename_application::{WantedRename, rename_symbol},
};

/// Renames the symbol at the caret (RENAME-001).
pub(crate) const RENAME: CommandId = CommandId::new("edit.rename");

/// What is said about a new name that cannot be one (RENAME-013).
pub(crate) const NOT_A_VALID_NAME: &str = "The new name is not a valid name.";

/// The argument of [`RENAME`] with the new name.
const NEW_NAME: &str = "newName";

/// The argument of [`RENAME`] that takes the other methods with the same name along.
const INCLUDE_OVERLOADS: &str = "includeOverloads";

/// The argument of [`RENAME`] that takes the name in comments along.
const INCLUDE_COMMENTS: &str = "includeComments";

/// The argument of [`RENAME`] that takes the name in strings along.
const INCLUDE_STRINGS: &str = "includeStrings";

/// The argument of [`RENAME`] that renames the file of a type with it.
const RENAME_FILE: &str = "renameFile";

/// The most UTF-16 code units that a new name may have (RENAME-028).
const MAXIMUM_NAME_LENGTH: usize = 512;

/// The input of [`RENAME`] (RENAME-023).
const PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    optional(NEW_NAME, "The new name of the symbol at the caret. It has to be given: the box that asks a person for it is not available yet."),
    optional(INCLUDE_OVERLOADS, "Whether the other methods with the same name are renamed too: true or false, which it is when left out."),
    optional(INCLUDE_COMMENTS, "Whether the name is replaced in comments too: true or false, which it is when left out."),
    optional(INCLUDE_STRINGS, "Whether the name is replaced in strings too: true or false, which it is when left out."),
    optional(RENAME_FILE, "Whether the file of a type is renamed with it: false, which it is when left out. true is not available yet."),
];

/// Returns the parameter `name` of a command that can be left out.
const fn optional(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: false }
}

/// A rename that is under way in an editor.
#[derive(Debug)]
pub(crate) struct RunningRename {
    /// The command that renames.
    command: WaitingCommand,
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
        .with_agent_access(AgentAccess::DependsOnState {
            explanation: "It needs the permission Change Closed Files when it would write a file that is not open, which is known once the language service \
                          has answered.",
        })
        .implemented_only_with(NEW_NAME);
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

/// Returns the name that `arguments` give, without the white space around it and without the sign that lets a keyword be a name (RENAME-013, RENAME-014).
///
/// # Errors
///
/// Returns that it is no name. Whether another one is valid only the language knows.
fn new_name(arguments: &CommandArguments) -> Result<String, String> {
    let given = arguments.get(NEW_NAME).unwrap_or_default().trim();
    let name = given.strip_prefix('@').unwrap_or(given);
    if name.is_empty() || name.encode_utf16().count() > MAXIMUM_NAME_LENGTH {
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
    match arguments.get(name) {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        Some(other) => Err(format!("{name} must be true or false, not \"{other}\".")),
    }
}

impl EditorView {
    /// Starts to rename the symbol at the caret as `arguments` say, in place of a rename that is under way in the window. Returns the number of the operation
    /// that an agent reads the end of, if any.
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
        if is_on(arguments, RENAME_FILE)? {
            return Err("Renaming the type's file is not available in Rustide yet.".to_owned());
        }
        let target = RenameTarget {
            position,
            has_overloads: is_on(arguments, INCLUDE_OVERLOADS)?,
            has_comments: is_on(arguments, INCLUDE_COMMENTS)?,
            has_strings: is_on(arguments, INCLUDE_STRINGS)?,
        };
        let wanted = WantedRename { snapshot, target, new_name: new_name(arguments)?, origin: CommandDispatcher::origin(context) };
        self.take_over_rename(context)?;
        let command = WaitingCommand::start(context);
        let operation = command.operation();
        let files = vec![self.file_path().to_path_buf()];
        let task = context.spawn(async move |view, task_context| {
            let outcome = rename_symbol(&view, wanted, task_context).await.map_err(|reason| {
                // Every reason can have a word of the file in it, such as the name of the symbol (RENAME-034).
                reason.first_without(files, "Nothing was renamed.")
            });
            let ended = view.update(task_context, |this, update_context| {
                if let Some(running) = this.rename.take() {
                    running.command.end(outcome, update_context);
                }
            });
            if let Err(error) = ended {
                tracing::debug!(%error, "an editor closed before its rename had ended");
            }
        });
        self.rename = Some(RunningRename { command, is_changing: false, _task: task });
        Ok(operation)
    }

    /// Gives up the rename that is under way in the window, and notes that the one of the window is this editor's from now on (RENAME-033).
    ///
    /// # Errors
    ///
    /// Returns that the changes of another rename are being made.
    fn take_over_rename(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let asking = context.weak_entity();
        let earlier = context.try_global::<RenamingEditor>().map(|renaming| renaming.0.clone()).filter(|other| *other != asking);
        self.replace_rename(context)?;
        if let Some(other) = earlier.and_then(|other| other.upgrade()) {
            other.update(context, |view, other_context| view.replace_rename(other_context))?;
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
        if self.rename.as_ref().is_some_and(|running| running.is_changing) {
            return Err("Another rename is being made.".to_owned());
        }
        self.give_up_rename("Another rename was started.", app);
        Ok(())
    }

    /// Gives up the rename of this editor for `reason`, which an agent reads as the end of its operation. What was written already is put back.
    pub(crate) fn give_up_rename(&mut self, reason: &str, app: &mut App) {
        if let Some(running) = self.rename.take() {
            running.command.give_up(reason, app);
        }
    }

    /// Notes that the changes of the rename are being made.
    pub(crate) const fn mark_rename_changing(&mut self) {
        if let Some(running) = &mut self.rename {
            running.is_changing = true;
        }
    }
}
