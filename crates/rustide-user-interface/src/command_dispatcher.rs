//! The [`CommandDispatcher`] type.

use std::{collections::HashMap, fmt, rc::Rc};

use gpui::{App, Global, SharedString};
use rustide_commands::{AgentPermission, Command, CommandArguments, CommandAvailability, CommandError, CommandId, CommandOutcome, CommandRegistry, MenuItem};

use crate::StatusMessage;

/// What runs when a command is run: it gets the command's arguments and returns why it could not run, if it could
/// not. Handlers need no window, so commands work headless (AGENTS.md rule 22).
pub type CommandHandler = Rc<dyn Fn(&CommandArguments, &mut App) -> Result<(), String>>;

/// What runs when a command that starts an operation is run: it gets the command's arguments and returns the operation's number, or why none could start. The
/// operation goes on after it returned.
pub type StartingCommandHandler = Rc<dyn Fn(&CommandArguments, &mut App) -> Result<u64, String>>;

/// What runs when a command of either kind is run.
type AnyCommandHandler = Rc<dyn Fn(&CommandArguments, &mut App) -> Result<CommandOutcome, String>>;

/// Says whether a command can run right now, such as Navigate Backward only while there is a place to go back to.
pub type CommandEnablement = Rc<dyn Fn(&App) -> bool>;

/// Says whether menus list a command's rows right now, such as Hide Selection only while something is selected.
pub type CommandVisibility = Rc<dyn Fn(&App) -> bool>;

/// Says whether a command has something to do right now, and if it does not, why. It is asked when the command is run.
pub type CommandRunCheck = Rc<dyn Fn(&App) -> Result<(), String>>;

/// Returns a command's label as it is now, such as "Save Customer.cs" while that document is the active one.
pub type CommandLabel = Rc<dyn Fn(&App) -> SharedString>;

/// Runs commands by identifier. Every menu row, toolbar button, key binding and automation request goes through it.
///
/// It is also the one place that says whether a command is implemented (AGENTS.md rule 30, NOTDONE-005): a command is
/// implemented when it is registered as [`CommandAvailability::Available`] with a handler. A command registered as
/// [`CommandAvailability::NotImplemented`], one registered as available with no handler, and an identifier that is not
/// registered at all are not implemented, because running them does nothing. Every control that runs a command asks
/// [`CommandDispatcher::is_implemented`] (or [`CommandDispatcher::is_menu_item_implemented`] for a menu row, and
/// [`CommandDispatcher::is_menu_implemented`] for a whole menu) when it is drawn, and draws itself in the theme's not-implemented colors while the answer is
/// no. A feature therefore removes the mark by registering the command as available with its handler; it never marks a control itself.
///
/// It is also the one place that says whether a command can run right now. A feature that has a command which can only
/// run in some states, such as Navigate Backward with a place to go back to (NAVHIST-033), gives it an enablement with
/// [`CommandDispatcher::set_enablement`]. Every control that runs the command asks [`CommandDispatcher::is_enabled`] when
/// it is drawn and draws itself disabled while the answer is no: menu rows are dimmed and toolbar buttons show their
/// disabled glyph and ignore the pointer. Running a disabled command, from a key or a mouse button, does nothing and
/// shows no message; only the outcome, which automation returns, says that it did not run (AGENTS.md rule 30). The
/// enablement answers for such a control, which gives no arguments. A run with arguments says itself what to act on, such
/// as the document an agent names by its path (UNDOREDO-061), so its handler decides whether that can be done.
///
/// A command that is always enabled may have nothing to do all the same, such as Home while Solution Explorer shows the whole solution (SETOOL-020). A feature
/// gives it a check with [`CommandDispatcher::set_run_check`]. Its controls are drawn as usual. Running it when the check says no ends as for a disabled
/// command, without a message, and the outcome has the check's reason. The check of a disabled command is asked too, so that the outcome can say why it is
/// disabled, such as which operation is running (GITBASE-030).
///
/// A command whose menu rows come and go, such as Start Automatic Outlining in the place of Stop Outlining (MENUBAR-031), gets a visibility with
/// [`CommandDispatcher::set_visibility`]. The menu names both commands in their order, whoever brings the rows, and every menu leaves out the rows of the
/// commands that are not visible when it opens.
///
/// And it is the one place that says what a command is called. A command whose label names what it applies to, such as
/// Save Selected Items (FILECMD-025), gets a computed label with [`CommandDispatcher::set_label`]. Every menu row and
/// tooltip that names the command asks [`CommandDispatcher::label`] when it is drawn.
#[derive(Default)]
pub struct CommandDispatcher {
    /// Every registered command.
    registry: CommandRegistry,
    /// The command listed for each identifier until a feature registers the real one, which hides it.
    placeholders: HashMap<CommandId, Command>,
    /// The handler of each command that has one.
    handlers: HashMap<CommandId, AnyCommandHandler>,
    /// The enablement of each command that can only run in some states.
    enablements: HashMap<CommandId, CommandEnablement>,
    /// The visibility of each command whose menu rows come and go.
    visibilities: HashMap<CommandId, CommandVisibility>,
    /// The check of each command that can be enabled and have nothing to do.
    run_checks: HashMap<CommandId, CommandRunCheck>,
    /// The label of each command whose label is computed when it is drawn.
    labels: HashMap<CommandId, CommandLabel>,
}

impl fmt::Debug for CommandDispatcher {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CommandDispatcher")
            .field("registry", &self.registry)
            .field("placeholder_count", &self.placeholders.len())
            .field("handler_count", &self.handlers.len())
            .field("enablement_count", &self.enablements.len())
            .field("visibility_count", &self.visibilities.len())
            .field("run_check_count", &self.run_checks.len())
            .field("label_count", &self.labels.len())
            .finish()
    }
}

impl Global for CommandDispatcher {}

impl CommandDispatcher {
    /// Registers `command` with the dispatcher of `app`, run by `handler` when it has one.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when a command with the same identifier is already registered.
    pub fn register(app: &mut App, command: Command, handler: Option<CommandHandler>) -> Result<(), CommandError> {
        let handler = handler
            .map(|handler| -> AnyCommandHandler { Rc::new(move |arguments, handler_app| handler(arguments, handler_app).map(|()| CommandOutcome::Completed)) });
        Self::register_any(app, command, handler)
    }

    /// Registers `command`, which starts an operation that goes on after the command has returned, such as a build or a fetch, run by `handler`.
    ///
    /// Running it returns [`CommandOutcome::Started`] with the operation's number. The feature keeps its operations as state under these numbers, where an
    /// agent reads how one went, and shows the user how far it is; starting one leaves the status bar alone.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when a command with the same identifier is already registered.
    pub fn register_starting(app: &mut App, command: Command, handler: StartingCommandHandler) -> Result<(), CommandError> {
        let handler: AnyCommandHandler =
            Rc::new(move |arguments, handler_app| handler(arguments, handler_app).map(|operation| CommandOutcome::Started { operation }));
        Self::register_any(app, command, Some(handler))
    }

    /// Registers `command`, run by `handler` when it has one.
    fn register_any(app: &mut App, command: Command, handler: Option<AnyCommandHandler>) -> Result<(), CommandError> {
        let id = command.id;
        let dispatcher = app.default_global::<Self>();
        dispatcher.registry.register(command)?;
        if let Some(handler) = handler {
            dispatcher.handlers.insert(id, handler);
        }
        Ok(())
    }

    /// Lists `command` as not implemented until a feature registers a command with the same identifier, which takes its place entirely: its label, its shortcut
    /// and everything else. It makes no difference which of the two is registered first.
    ///
    /// The shell registers a placeholder for each command that it lists in its own menus and toolbars but that a feature brings, so that the command keeps its
    /// row, drawn as not implemented, while there is no such feature (AGENTS.md rules 30 and 60).
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when a placeholder with the same identifier is already registered.
    pub fn register_placeholder(app: &mut App, command: Command) -> Result<(), CommandError> {
        let placeholders = &mut app.default_global::<Self>().placeholders;
        if placeholders.contains_key(&command.id) {
            return Err(CommandError::DuplicateId { id: command.id });
        }
        placeholders.insert(command.id, command.not_implemented());
        Ok(())
    }

    /// Adds `permission` to the one list of what the user can allow AI agents to do (ADR 0006). A feature adds its own, and its commands name them in their
    /// [`rustide_commands::AgentAccess`]. Permissions only limit agents: [`CommandDispatcher::run`] runs a command for a person whatever it needs.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicatePermission`] when a permission with the same name is already in the list.
    pub fn add_permission(app: &mut App, permission: AgentPermission) -> Result<(), CommandError> {
        app.default_global::<Self>().registry.add_permission(permission)
    }

    /// Returns every permission, in the order they were added.
    pub fn permissions(app: &App) -> Vec<AgentPermission> {
        app.try_global::<Self>().map_or_default(|dispatcher| dispatcher.registry.permissions().to_vec())
    }

    /// Makes the command `id` run only while `enablement` says it can; it replaces an earlier enablement of the same
    /// command.
    pub fn set_enablement(app: &mut App, id: CommandId, enablement: CommandEnablement) {
        app.default_global::<Self>().enablements.insert(id, enablement);
    }

    /// Returns whether the command `id` can run right now: it has no enablement, or its enablement says it can.
    pub fn is_enabled(app: &App, id: CommandId) -> bool {
        let enablement = app.try_global::<Self>().and_then(|dispatcher| dispatcher.enablements.get(&id).map(Rc::clone));
        enablement.is_none_or(|enablement| enablement(app))
    }

    /// Makes menus list the command `id` only while `visibility` says so; it replaces an earlier visibility of the same command. The command may be registered
    /// later, or never.
    ///
    /// It is asked when a menu that names the command opens and when automation reads such a menu, never while menus are only drawn, so an open menu keeps its
    /// rows. It answers from what is in memory, and not from the view that opens the menu, which cannot be read at that moment.
    ///
    /// A separator that is left with no rows on one of its sides goes too, and a submenu left with no rows is drawn as an empty one. The title of a menu of
    /// the menu strip is marked by all the rows the menu can have (NOTDONE-002). Only menu rows follow the visibility: the command's shortcuts and runs from
    /// elsewhere go by its enablement.
    pub fn set_visibility(app: &mut App, id: CommandId, visibility: CommandVisibility) {
        app.default_global::<Self>().visibilities.insert(id, visibility);
    }

    /// Returns whether menus list the command `id` right now: it has no visibility, or its visibility says so.
    pub fn is_visible(app: &App, id: CommandId) -> bool {
        let visibility = app.try_global::<Self>().and_then(|dispatcher| dispatcher.visibilities.get(&id).map(Rc::clone));
        visibility.is_none_or(|visibility| visibility(app))
    }

    /// Makes the command `id` do nothing, silently, whenever `check` says that it has nothing to do; it replaces an earlier check of the same command. Unlike
    /// an enablement it does not change how the command's controls are drawn.
    pub fn set_run_check(app: &mut App, id: CommandId, check: CommandRunCheck) {
        app.default_global::<Self>().run_checks.insert(id, check);
    }

    /// Makes `label` say what the command `id` is called, instead of the label it was registered with; it replaces an
    /// earlier computed label of the same command. It is asked each time a control that names the command is drawn, so it
    /// answers from what is in memory.
    pub fn set_label(app: &mut App, id: CommandId, label: CommandLabel) {
        app.default_global::<Self>().labels.insert(id, label);
    }

    /// Returns what the command `id` is called right now: its computed label when it has one, otherwise the label it was
    /// registered with, or its identifier when it is not registered.
    pub fn label(app: &App, id: CommandId) -> SharedString {
        let label = app.try_global::<Self>().and_then(|dispatcher| dispatcher.labels.get(&id).map(Rc::clone));
        label.map_or_else(|| Self::command(app, id).map_or_else(|| id.as_str(), |command| command.label).into(), |label| label(app))
    }

    /// Returns the command `id`, or `None` when it is not registered.
    pub fn command(app: &App, id: CommandId) -> Option<Command> {
        app.try_global::<Self>().and_then(|dispatcher| dispatcher.registry.get(id).or_else(|| dispatcher.placeholders.get(&id)).cloned())
    }

    /// Returns every registered command, and the placeholders of those that no feature registered, sorted by identifier.
    pub fn commands(app: &App) -> Vec<Command> {
        let Some(dispatcher) = app.try_global::<Self>() else { return Vec::new() };
        let placeholders = dispatcher.placeholders.values().filter(|placeholder| dispatcher.registry.get(placeholder.id).is_none());
        let mut commands: Vec<Command> = dispatcher.registry.commands().chain(placeholders).cloned().collect();
        commands.sort_by_key(|command| command.id);
        commands
    }

    /// Returns whether the command `id` does something when run: it is registered as available and has a handler.
    pub fn is_implemented(app: &App, id: CommandId) -> bool {
        app.try_global::<Self>().is_some_and(|dispatcher| dispatcher.registry.is_implemented(id) && dispatcher.handlers.contains_key(&id))
    }

    /// Returns whether the menu row `item` is drawn as implemented: a command row follows its command, and a submenu
    /// row is implemented exactly when a command row inside it, at any depth, is (NOTDONE-002).
    pub fn is_menu_item_implemented(app: &App, item: &MenuItem) -> bool {
        item.is_implemented(|id| Self::is_implemented(app, id))
    }

    /// Returns whether the menu of rows `items`, such as a menu of the menu strip, is drawn as implemented: whether a
    /// command row in it, at any depth, is implemented (NOTDONE-002).
    pub fn is_menu_implemented(app: &App, items: &[MenuItem]) -> bool {
        MenuItem::contains_implemented_command(items, &|id| Self::is_implemented(app, id))
    }

    /// Runs the command `id` with `arguments`. A command that is not implemented, has no handler, or cannot run shows
    /// a status bar message saying so, and the outcome says the same. A command that is disabled right now and gets no
    /// arguments, or whose check says that it has nothing to do, does nothing and shows no message; only its outcome says
    /// it did not run. A run with arguments names what to act on, so whether that can be done is the handler's to say.
    pub fn run(id: CommandId, arguments: &CommandArguments, app: &mut App) -> CommandOutcome {
        let Some(command) = Self::command(app, id) else {
            tracing::warn!(%id, "a command that is not registered was run");
            return CommandOutcome::Unknown;
        };
        let handler = app.try_global::<Self>().and_then(|dispatcher| dispatcher.handlers.get(&id).map(Rc::clone));
        let outcome = match handler.filter(|_| command.availability == CommandAvailability::Available) {
            Some(handler) => {
                if let Err(message) = Self::check_can_run(app, &command, arguments) {
                    return CommandOutcome::Failed { message };
                }
                match command.check_arguments(arguments) {
                    Ok(()) => handler(arguments, app).unwrap_or_else(|message| CommandOutcome::Failed { message }),
                    Err(error) => CommandOutcome::Failed { message: error.to_string() },
                }
            }
            None => CommandOutcome::NotImplemented { message: not_available_message(command.label) },
        };
        match &outcome {
            CommandOutcome::NotImplemented { message } | CommandOutcome::Failed { message } => StatusMessage::set(app, message.clone()),
            CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Unknown => {}
        }
        outcome
    }

    /// Returns why running `command` with `arguments` does nothing right now, if it does not: it has nothing to do, or it is disabled and no argument names
    /// something else to act on.
    fn check_can_run(app: &App, command: &Command, arguments: &CommandArguments) -> Result<(), String> {
        let check = app.try_global::<Self>().and_then(|dispatcher| dispatcher.run_checks.get(&command.id).map(Rc::clone));
        check.map_or(Ok(()), |check| check(app))?;
        if !arguments.is_empty() || Self::is_enabled(app, command.id) { Ok(()) } else { Err(not_enabled_message(command.label)) }
    }
}

/// Returns the outcome message of a command labelled `label` that is disabled right now. It is not shown in the status
/// bar: a disabled control does nothing, silently (NAVHIST-033).
pub(crate) fn not_enabled_message(label: &str) -> String {
    format!("{} is disabled right now.", label.trim_end_matches("..."))
}

/// Returns the status bar message for a command labelled `label` that does nothing yet.
pub(crate) fn not_available_message(label: &str) -> String {
    format!("{} is not available in Rustide yet.", label.trim_end_matches("..."))
}

#[cfg(test)]
#[path = "../tests/unit/command_dispatcher.rs"]
mod tests;
