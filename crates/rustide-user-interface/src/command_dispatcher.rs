//! The [`CommandDispatcher`] type.

use std::{
    collections::{BTreeSet, HashMap},
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AsyncApp, Global, SharedString};
use rustide_commands::{
    AgentAccess, AgentPermission, Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandOutcome, CommandRegistry, Guarded, MenuItem,
    ParameterKind, PermissionNeed,
};

use crate::{
    AgentPermissions, ExitProgress, FileAccess, QuestionService, StatusMessage, TextByReader, ToolWindowId,
    exiting::{EXITING_MESSAGE, exit_progress},
    origin_in_force::OriginInForce,
};

/// What runs when a command is run: it gets the command's arguments and returns why it could not run, if it could
/// not. Handlers need no window, so commands work headless (AGENTS.md rule 22).
pub type CommandHandler = Rc<dyn Fn(&CommandArguments, &mut App) -> Result<(), String>>;

/// What runs when a command that starts an operation is run: it gets the command's arguments and returns the operation's number, or why none could start. The
/// operation goes on after it returned.
pub type StartingCommandHandler = Rc<dyn Fn(&CommandArguments, &mut App) -> Result<u64, String>>;

/// What runs when a command that starts an operation only for some of its runs is run: it gets the command's arguments and returns the operation's number, or
/// `None` when the command did all its work already, or why it could not run.
pub type MaybeStartingCommandHandler = Rc<dyn Fn(&CommandArguments, &mut App) -> Result<Option<u64>, String>>;

/// What runs when a command of any kind is run.
type AnyCommandHandler = Rc<dyn Fn(&CommandArguments, &mut App) -> Result<CommandOutcome, String>>;

/// Says whether a command can run right now, such as Navigate Backward only while there is a place to go back to.
pub type CommandEnablement = Rc<dyn Fn(&App) -> bool>;

/// Says whether a command that acts on one of several tool windows can run right now: on the given one, such as the one whose toolbar has a button for it, or
/// on the one that it would act on now when none is given.
pub type ToolWindowCommandEnablement = Rc<dyn Fn(Option<ToolWindowId>, &App) -> bool>;

/// Says whether menus list a command's rows right now, such as Hide Selection only while something is selected.
pub type CommandVisibility = Rc<dyn Fn(&App) -> bool>;

/// Says whether a command has something to do right now, and if it does not, why. It is asked when the command is run.
pub type CommandRunCheck = Rc<dyn Fn(&App) -> Result<(), String>>;

/// Returns a command's label as it is now, such as "Save Customer.cs" while that document is the active one.
pub type CommandLabel = Rc<dyn Fn(&App) -> SharedString>;

/// Says what an agent needs now to run a command with some arguments: the permissions, or the reason, in a sentence, why only the user may run it. It is asked
/// before the command runs and changes nothing.
pub type CommandAgentNeeds = Rc<dyn Fn(&CommandArguments, &App) -> Result<Vec<&'static AgentPermission>, &'static str>>;

/// Is told which command the user runs, before it runs.
pub type UserCommandListener = Rc<dyn Fn(CommandId, &mut App)>;

/// Why agents may not run a command that says that its needs depend on the state, while nothing says what they are.
const UNKNOWN_NEEDS: &str = "Rustide cannot say what an AI agent needs for it, so only the user can run it.";

/// Runs commands by identifier. Every menu row, toolbar button, key binding and automation request goes through it.
///
/// It is also the one place that says whether a command is implemented (AGENTS.md rule 30, NOTDONE-005): a command is
/// implemented when it is registered as available ([`CommandAvailability`](rustide_commands::CommandAvailability)) with a
/// handler. A command registered as not implemented, one registered as available with no handler, and an identifier that is not
/// registered at all are not implemented, because running them does nothing. One registered as implemented only with a certain argument is not either,
/// because controls give none, but it runs with that argument. Every control that runs a command asks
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
///
/// And it knows on whose behalf a command runs (QUESTION-065). A command that a window or a key runs comes from the user. Whoever answers an agent runs the
/// request inside [`CommandDispatcher::update_for`], and a feature that goes on with an agent's work later does so inside
/// [`CommandDispatcher::run_for`]. Commands that a command runs have the same origin.
///
/// What an agent's work leaves for the end of the update in which it runs is the agent's too (MCPOPTIONS-055): work that it defers, an event that a
/// subscriber answers and a change that an observer answers, and what those leave in turn. A feature does nothing for that and may rely on it: until that
/// update has ended, nothing of it counts as the user's, however often work leaves work. Inside [`CommandDispatcher::update_for`] the whole update is the
/// agent's. With [`CommandDispatcher::run_for`] alone, what the agent's work left is told apart from what others left in the same update, piece by piece,
/// as long as work leaves work no more than [`CommandDispatcher::LATER_STEPS_KEPT_APART`] times. From then on everything in that update that nobody else
/// is behind counts as the agent's, also what a person's command left that deep. What a person's command leaves is nobody's in particular, as it always
/// was, and costs a person nothing.
///
/// Three things are outside of that. gpui tells an observer once about something that changed several times in one update, where the first change stands.
/// So when a person's work changed it before an agent's work did, in the same update, the observer answers as for the person. What runs because the
/// agent's work dropped something, when that is released, is the agent's only inside [`CommandDispatcher::update_for`]. And nothing that comes back in a
/// later update knows the agent: a task, a timer, the next frame, an answer from outside. A feature that goes on later therefore reads
/// [`CommandDispatcher::origin`] when its command starts, keeps it and goes on inside [`CommandDispatcher::run_for`], as the commands of documents do
/// once the disk has answered.
///
/// So it is also the place that keeps from agents what is for the user only (ADR 0006, point 7; OPTIONS-080). A command whose access is
/// [`AgentAccess::UserOnly`], or whose needs say so at the moment, does not run while an agent is behind it, also when a command that the agent may run runs it
/// inside. The same holds for a command that needs a permission which is off ([`AgentPermissions`]). The outcome of the command that the agent runs says why
/// too, so that it does not look as if all of it had been done.
///
/// Why a command failed goes into the status bar, where agents read it too. A handler whose reason repeats or tells something of what is kept from agents
/// returns what [`CommandDispatcher::reason_for`] makes of it, one whose reason is about a frame of a paused program what
/// [`CommandDispatcher::reason_about_frame`] does, and one whose reason names files, or projects by their files, what
/// [`CommandDispatcher::reason_naming_files`] does (FILEOP-217). [`CommandDispatcher::reason_by_reader`] is for one of which agents read another text for
/// another cause.
#[derive(Default)]
pub struct CommandDispatcher {
    /// Every registered command.
    registry: CommandRegistry,
    /// The command listed for each identifier until a feature registers the real one, which hides it.
    placeholders: HashMap<CommandId, Command>,
    /// The handler of each command that has one.
    handlers: HashMap<CommandId, AnyCommandHandler>,
    /// The enablement of each command that can only run in some states.
    enablements: HashMap<CommandId, ToolWindowCommandEnablement>,
    /// The visibility of each command whose menu rows come and go.
    visibilities: HashMap<CommandId, CommandVisibility>,
    /// The check of each command that can be enabled and have nothing to do.
    run_checks: HashMap<CommandId, CommandRunCheck>,
    /// The label of each command whose label is computed when it is drawn.
    labels: HashMap<CommandId, CommandLabel>,
    /// What says what agents need now, of each command whose needs depend on the state.
    agent_needs: HashMap<CommandId, CommandAgentNeeds>,
    /// What says what agents need now beside what the command names itself, of each command that has something like that.
    further_agent_needs: HashMap<CommandId, CommandAgentNeeds>,
    /// What is told before the user's commands run.
    user_command_listeners: Vec<UserCommandListener>,
    /// On whose behalf commands run now.
    origin: Rc<OriginInForce>,
    /// How many commands were kept from agents so far.
    refusal_count: u64,
    /// Why the last of them did not run.
    last_refusal: String,
    /// The reason that the handler which runs has returned, or is about to, when it is kept from agents.
    guarded_reason: Option<Guarded<String>>,
    /// The file of the frame that this reason is about, if it is about one.
    reason_frame_file: Option<PathBuf>,
    /// This reason with what some agents read in its place, if there is something like that.
    reason_by_reader: Option<TextByReader>,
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
            .field("agent_needs_count", &self.agent_needs.len())
            .field("further_agent_needs_count", &self.further_agent_needs.len())
            .field("user_command_listener_count", &self.user_command_listeners.len())
            .field("origin", &self.origin)
            .field("refusal_count", &self.refusal_count)
            .field("last_refusal", &self.last_refusal)
            .field("guarded_reason", &self.guarded_reason)
            .field("reason_frame_file", &self.reason_frame_file)
            .field("reason_by_reader", &self.reason_by_reader)
            .finish()
    }
}

impl Global for CommandDispatcher {}

impl CommandDispatcher {
    /// How often work that an agent's work left for the end of an update may leave work again while it is still told apart from what others left in the
    /// same update. Deeper than that, all of it counts as the agent's.
    pub const LATER_STEPS_KEPT_APART: usize = OriginInForce::STEPS_KEPT_APART;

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

    /// Registers `command`, which starts an operation or is done at once, depending on its arguments and the state, run by `handler`: such as one that opens a
    /// dialog, and with a name as its argument does the work without one.
    ///
    /// Running it returns [`CommandOutcome::Started`] with the operation's number when the handler gives one, as for
    /// [`CommandDispatcher::register_starting`], and [`CommandOutcome::Completed`] otherwise.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when a command with the same identifier is already registered.
    pub fn register_maybe_starting(app: &mut App, command: Command, handler: MaybeStartingCommandHandler) -> Result<(), CommandError> {
        let handler: AnyCommandHandler = Rc::new(move |arguments, handler_app| {
            let operation = handler(arguments, handler_app)?;
            Ok(operation.map_or(CommandOutcome::Completed, |operation| CommandOutcome::Started { operation }))
        });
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

    /// Makes `needs` say what an agent needs to run the command `id`, whose access is [`AgentAccess::DependsOnState`]; it replaces an earlier one of the same
    /// command. For every other access it changes nothing: what a command needs is fixed when it is registered and cannot be weakened later.
    pub fn set_agent_needs(app: &mut App, id: CommandId, needs: CommandAgentNeeds) {
        app.default_global::<Self>().agent_needs.insert(id, needs);
    }

    /// Makes `needs` say what an agent needs now to run the command `id` beside the permissions that its [`AgentAccess::NeedsPermissions`] names; it replaces
    /// an earlier one of the same command. It can only add to those, so that a refusal names everything that is missing at once (MCPOPTIONS-043). For every
    /// other access it changes nothing.
    pub fn set_further_agent_needs(app: &mut App, id: CommandId, needs: CommandAgentNeeds) {
        app.default_global::<Self>().further_agent_needs.insert(id, needs);
    }

    /// Returns the permissions that an agent needs to run `command` with `arguments` now. This is the one source of that (ADR 0006, point 5): automation
    /// refuses the command while one of them is off.
    ///
    /// # Errors
    ///
    /// Returns why no agent may run it whatever is on, in a sentence for agents: only the user may, or its access depends on the state and nothing says what
    /// it needs.
    pub fn agent_needs(app: &App, command: &Command, arguments: &CommandArguments) -> Result<Vec<&'static AgentPermission>, &'static str> {
        match command.agent_access {
            AgentAccess::Harmless => Ok(Vec::new()),
            AgentAccess::NeedsPermissions(needs) => {
                let mut permissions: Vec<_> = needs.iter().filter(|need| need.applies_to(arguments)).map(PermissionNeed::permission).collect();
                let further = app.try_global::<Self>().and_then(|dispatcher| dispatcher.further_agent_needs.get(&command.id).map(Rc::clone));
                let added = further.map_or_else(|| Ok(Vec::new()), |further_needs| further_needs(arguments, app))?;
                permissions.extend(added);
                Ok(permissions)
            }
            AgentAccess::DependsOnState { .. } => {
                let needs = app.try_global::<Self>().and_then(|dispatcher| dispatcher.agent_needs.get(&command.id).map(Rc::clone));
                needs.map_or(Err(UNKNOWN_NEEDS), |needs| needs(arguments, app))
            }
            AgentAccess::UserOnly { reason } => Err(reason),
        }
    }

    /// Tells `listener` of each command that the user runs, also of those that such a command runs, before it runs and whether it can run or not. For a mode
    /// that any command of the user ends, such as an incremental search (QUICKFIND-037). What agents run is not told.
    ///
    /// The listener may run while a feature is in the middle of something that runs a command, so it does as little as it can.
    pub fn listen_to_user_commands(app: &mut App, listener: UserCommandListener) {
        app.default_global::<Self>().user_command_listeners.push(listener);
    }

    /// Runs `work`, with every command in it, on behalf of `origin`, and returns what it returns. A feature does this for what it finishes later than the
    /// command that started it, with the origin that it kept. What the work for an agent leaves for the end of the update is the agent's as well. What work
    /// for the user or for Rustide leaves is nobody's in particular, or the agent's inside whose work it runs.
    pub fn run_for<T>(app: &mut App, origin: CommandOrigin, work: impl FnOnce(&mut App) -> T) -> T {
        let in_force = Self::origin_in_force(app);
        in_force.run_for(app, origin, work)
    }

    /// Runs `work` in an update of its own, all of which is done on behalf of `origin`, and returns what `work` returns. Whoever answers an agent does this
    /// for each request: until the update has ended, everything in it that nobody else is behind is the agent's, however often work leaves work, and
    /// afterwards nothing of the agent is left. For anybody else it is [`CommandDispatcher::run_for`] in an update of its own.
    pub fn update_for<T>(app: &AsyncApp, origin: CommandOrigin, work: impl FnOnce(&mut App) -> T) -> T {
        let (result, hold) = app.update(|update_app| {
            let in_force = Self::origin_in_force(update_app);
            let hold = matches!(origin, CommandOrigin::Agent(_)).then(|| in_force.hold_for_the_update(origin));
            (in_force.run_for(update_app, origin, work), hold)
        });
        // The update has ended, so everything that the work left has run.
        drop(hold);
        result
    }

    /// Returns `reason`, for which the command that runs now fails, as its handler returns it: the reason itself for a person, and for an agent that may not
    /// read it the words that say so and name the permission. The status bar then shows the person the reason and gives an agent nothing of it (DEBUGRUN-082).
    /// A handler that passes on why a command inside it failed leaves that as it is.
    pub fn reason_for(app: &mut App, reason: Guarded<String>) -> String {
        let told = AgentPermissions::read(app, &reason).cloned().unwrap_or_else(|withheld| withheld);
        let dispatcher = app.default_global::<Self>();
        dispatcher.guarded_reason = Some(reason);
        dispatcher.reason_frame_file = None;
        dispatcher.reason_by_reader = None;
        told
    }

    /// Returns `reason`, for which the command that runs now fails, as its handler returns it, when it tells something of a frame of the paused program whose
    /// source is the file at `frame_file`. The status bar then shows it as [`StatusMessage::set_about_frame`] does (DEBUGRUN-117). Whoever runs the command
    /// gets it as it is, so the handler has checked before that they may be told of the frame ([`crate::DebugService::check_frame_file`]).
    pub fn reason_about_frame(app: &mut App, reason: String, frame_file: Option<&Path>) -> String {
        let dispatcher = app.default_global::<Self>();
        dispatcher.guarded_reason = Some(Guarded::open(reason.clone()));
        dispatcher.reason_frame_file = frame_file.map(Path::to_path_buf);
        dispatcher.reason_by_reader = None;
        reason
    }

    /// Returns `reason`, for which the command that runs now fails, as its handler returns it, when it can name each of `files`, or a project or an item by
    /// its file. The status bar then shows it as [`StatusMessage::set_naming_files`] does: an agent that may not use all of them reads `instead`, which names
    /// none (REFS-056, FILEOP-217). Whoever runs the command gets the reason as it is, so the handler has checked before that they may use the files, or says
    /// nothing in it that they did not give themselves.
    pub fn reason_naming_files(app: &mut App, reason: String, files: Vec<PathBuf>, instead: impl Into<String>) -> String {
        let text = TextByReader::new(reason);
        Self::reason_by_reader(app, if files.is_empty() { text } else { text.or_without(files, instead) })
    }

    /// Returns `reason`, for which the command that runs now fails, as its handler returns it. The status bar then shows it as
    /// [`StatusMessage::set_by_reader`] does: some agents read another text in its place. Whoever runs the command gets the reason as a person reads it, so
    /// what [`Self::reason_naming_files`] says of the handler holds here too.
    pub fn reason_by_reader(app: &mut App, reason: TextByReader) -> String {
        let told = reason.text().to_owned();
        let dispatcher = app.default_global::<Self>();
        dispatcher.guarded_reason = Some(Guarded::open(told.clone()));
        dispatcher.reason_frame_file = None;
        dispatcher.reason_by_reader = Some(reason);
        told
    }

    /// Returns on whose behalf commands run now: the user, an agent, or Rustide itself while no command runs.
    pub fn origin(app: &App) -> CommandOrigin {
        app.try_global::<Self>().and_then(|dispatcher| dispatcher.origin.current()).unwrap_or(CommandOrigin::Rustide)
    }

    /// Makes the command `id` run only while `enablement` says it can; it replaces an earlier enablement of the same
    /// command.
    pub fn set_enablement(app: &mut App, id: CommandId, enablement: CommandEnablement) {
        Self::set_tool_window_enablement(app, id, Rc::new(move |_, enabled_app| enablement(enabled_app)));
    }

    /// Makes the command `id`, which acts on one of several tool windows, run only while `enablement` says it can; it replaces an earlier enablement of the
    /// same command. The controls of such a tool window ask for that window ([`Self::is_enabled_in`]), so a press on one of them has to make the command act
    /// on it before the command runs.
    pub fn set_tool_window_enablement(app: &mut App, id: CommandId, enablement: ToolWindowCommandEnablement) {
        app.default_global::<Self>().enablements.insert(id, enablement);
    }

    /// Returns whether the command `id` can run right now: it has no enablement, or its enablement says it can.
    pub fn is_enabled(app: &App, id: CommandId) -> bool {
        Self::is_enabled_in(app, id, None)
    }

    /// Returns whether the command `id` can run right now on `tool_window`, or where it would act now when that is `None`. Only a command with an enablement
    /// for tool windows ([`Self::set_tool_window_enablement`]) makes a difference between them.
    pub fn is_enabled_in(app: &App, id: CommandId, tool_window: Option<ToolWindowId>) -> bool {
        let enablement = app.try_global::<Self>().and_then(|dispatcher| dispatcher.enablements.get(&id).map(Rc::clone));
        enablement.is_none_or(|enablement| enablement(tool_window, app))
    }

    /// Makes menus list the command `id` only while `visibility` says so; it replaces an earlier visibility of the same command. The command may be registered
    /// later, or never.
    ///
    /// It is asked when a menu that names the command opens and when automation reads such a menu, never while menus are only drawn, so an open menu keeps its
    /// rows. It answers from what is in memory, and not from the view that opens the menu, which cannot be read at that moment.
    ///
    /// A separator that is left with no rows on one of its sides goes too, and a submenu left with no rows is drawn as an empty one, unless it has a
    /// visibility of its own. The title of a menu of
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

    /// Returns what the command `id` is called right now: its computed label when it has one, otherwise the full label it was
    /// registered with, or its identifier when it is not registered.
    pub fn label(app: &App, id: CommandId) -> SharedString {
        Self::label_from(app, id, Command::full_label)
    }

    /// Returns what the row of the command `id` in a submenu is called right now: as [`CommandDispatcher::label`], but by its short label when it has two.
    pub(crate) fn label_in_submenu(app: &App, id: CommandId) -> SharedString {
        Self::label_from(app, id, |command| command.label)
    }

    /// Returns the computed label of the command `id`, or the one that `registered` picks of those it was registered with.
    fn label_from(app: &App, id: CommandId, registered: fn(&Command) -> &'static str) -> SharedString {
        let label = app.try_global::<Self>().and_then(|dispatcher| dispatcher.labels.get(&id).map(Rc::clone));
        label.map_or_else(|| Self::command(app, id).map_or_else(|| id.as_str(), |command| registered(&command)).into(), |label| label(app))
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
    /// a status bar message saying so, and why if the command names an obstacle, and the outcome says the same. A command that is disabled right now and gets
    /// no arguments, or whose check says that it has nothing to do, does nothing and shows no message; only its outcome says
    /// it did not run. A run with arguments names what to act on, so whether that can be done is the handler's to say.
    ///
    /// The command runs for the user, unless something runs it on behalf of somebody else ([`CommandDispatcher::run_for`]). When it ended well and a question
    /// opened meanwhile, the outcome is [`CommandOutcome::Asked`] (QUESTION-064).
    ///
    /// While an agent is behind it, a command that is for the user only, or that needs a permission which is off, does not run, and the status bar stays as it
    /// is. Its outcome, and that of the command that ran it, is [`CommandOutcome::Failed`] with the reason, and the log notes it. This is the one place that
    /// checks what agents may do (ADR 0006, point 5), before anything else is looked at.
    pub fn run(id: CommandId, arguments: &CommandArguments, app: &mut App) -> CommandOutcome {
        let origin = app.try_global::<Self>().and_then(|dispatcher| dispatcher.origin.current()).unwrap_or(CommandOrigin::User);
        Self::run_for(app, origin, |origin_app| {
            if let Err(message) = Self::check_is_allowed(origin, id, arguments, origin_app) {
                tracing::warn!(%id, message, "a command was refused to an AI agent");
                let dispatcher = origin_app.default_global::<Self>();
                dispatcher.refusal_count += 1;
                dispatcher.last_refusal.clone_from(&message);
                return CommandOutcome::Failed { message };
            }
            if origin == CommandOrigin::User {
                for listener in origin_app.default_global::<Self>().user_command_listeners.clone() {
                    listener(id, origin_app);
                }
            }
            let refusal_count = origin_app.default_global::<Self>().refusal_count;
            let outcome = Self::run_now(id, arguments, origin_app);
            let dispatcher = origin_app.default_global::<Self>();
            let looks_done = matches!(outcome, CommandOutcome::Completed | CommandOutcome::Failed { .. });
            if looks_done && dispatcher.refusal_count > refusal_count { CommandOutcome::Failed { message: dispatcher.last_refusal.clone() } } else { outcome }
        })
    }

    /// Checks that `origin` may run the command `id` with `arguments` at all. Only an agent may not, when the command is for the user only or a permission that
    /// it needs is off.
    ///
    /// # Errors
    ///
    /// Returns why not, as the sentences that the agent gets.
    fn check_is_allowed(origin: CommandOrigin, id: CommandId, arguments: &CommandArguments, app: &App) -> Result<(), String> {
        match origin {
            CommandOrigin::Agent(_) => {
                let Some(command) = Self::command(app, id) else { return Ok(()) };
                let needs = Self::agent_needs(app, &command, arguments).map_err(agent_refusal)?;
                check_permissions(&needs, &AgentPermissions::names_on(app))
            }
            CommandOrigin::User | CommandOrigin::Rustide => Ok(()),
        }
    }

    /// Does `work` on behalf of `origin` while exactly the permissions called `names_on` are on, whatever the user's settings say. What `work` leaves for later
    /// goes by the settings. This is for tests only: in Rustide itself nothing but the settings switches a permission on (MCPOPTIONS-055).
    #[cfg(any(test, feature = "fixtures"))]
    pub fn run_with_permissions<R>(app: &mut App, origin: CommandOrigin, names_on: BTreeSet<&'static str>, work: impl FnOnce(&mut App) -> R) -> R {
        let before = AgentPermissions::give(app, Some(names_on));
        let result = Self::run_for(app, origin, work);
        AgentPermissions::give(app, before);
        result
    }

    /// Runs the command `id` with `arguments`, once the origin is set.
    fn run_now(id: CommandId, arguments: &CommandArguments, app: &mut App) -> CommandOutcome {
        if exit_progress(app) != ExitProgress::Running {
            return CommandOutcome::Failed { message: EXITING_MESSAGE.to_owned() };
        }
        let Some(command) = Self::command(app, id) else {
            tracing::warn!(%id, "a command that is not registered was run");
            return CommandOutcome::Unknown;
        };
        app.default_global::<Self>().guarded_reason = None;
        let handler = app.try_global::<Self>().and_then(|dispatcher| dispatcher.handlers.get(&id).map(Rc::clone));
        let outcome = match handler.filter(|_| command.is_implemented_with(arguments)) {
            Some(handler) => {
                if let Err(message) = Self::check_can_run(app, &command, arguments) {
                    return CommandOutcome::Failed { message };
                }
                match command.check_arguments(arguments) {
                    Ok(()) => {
                        let last_question = QuestionService::last_number(app);
                        match handler(arguments, app) {
                            Ok(outcome) => {
                                let asked = QuestionService::open(app).map(|question| question.id.get()).filter(|number| *number > last_question);
                                asked.map_or(outcome, |question| CommandOutcome::Asked { question })
                            }
                            Err(message) => CommandOutcome::Failed { message },
                        }
                    }
                    Err(error) => CommandOutcome::Failed { message: error.to_string() },
                }
            }
            None => CommandOutcome::NotImplemented { message: not_implemented_message(&command) },
        };
        match &outcome {
            CommandOutcome::NotImplemented { message } | CommandOutcome::Failed { message } => {
                Self::tell_reason(app, message.clone());
            }
            CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } | CommandOutcome::Unknown => {}
        }
        outcome
    }

    /// Shows in the status bar why something failed, with what [`Self::reason_for`], [`Self::reason_about_frame`] or [`Self::reason_by_reader`] said last about
    /// who may read it, if `message` is that reason. Whatever runs the work of a command later than the command itself, such as once the user has chosen a
    /// file, says it with this.
    pub fn tell_reason(app: &mut App, message: String) {
        let dispatcher = app.default_global::<Self>();
        let guarded = dispatcher.guarded_reason.clone().filter(|reason| *reason.unguarded() == message);
        let frame_file = dispatcher.reason_frame_file.clone().filter(|_| guarded.is_some());
        let by_reader = dispatcher.reason_by_reader.clone().filter(|_| guarded.is_some());
        match by_reader {
            Some(reason) => StatusMessage::set_by_reader(app, reason),
            None => StatusMessage::set_reason(app, guarded.unwrap_or_else(|| Guarded::open(message)), frame_file.as_deref()),
        }
    }

    /// Returns the value that says on whose behalf what runs in `app` runs.
    fn origin_in_force(app: &mut App) -> Rc<OriginInForce> {
        if let Some(dispatcher) = app.try_global::<Self>() {
            return Rc::clone(&dispatcher.origin);
        }
        Rc::clone(&app.default_global::<Self>().origin)
    }

    /// Returns why running `command` with `arguments` does nothing right now, if it does not: it has nothing to do, or it is disabled and no argument names
    /// something else to act on.
    fn check_can_run(app: &App, command: &Command, arguments: &CommandArguments) -> Result<(), String> {
        let check = app.try_global::<Self>().and_then(|dispatcher| dispatcher.run_checks.get(&command.id).map(Rc::clone));
        if let Some(Err(reason)) = check.map(|check| check(app)) {
            // About a path that an agent may not use nothing else is said, whatever the command could do now (MCPOPTIONS-062).
            let access = FileAccess::now(app);
            let paths =
                command.parameters.iter().filter(|parameter| parameter.kind == ParameterKind::Path).filter_map(|parameter| arguments.get(parameter.name));
            paths.map(Path::new).try_for_each(|path| access.check(path, None))?;
            return Err(reason);
        }
        if !arguments.is_empty() || Self::is_enabled(app, command.id) { Ok(()) } else { Err(not_enabled_message(command.full_label())) }
    }
}

/// Where the user finds the permissions.
const PERMISSIONS_PLACE: &str = "in Tools > Options > MCP > Dangerous Actions";

/// Checks that each of `needs` is among the permissions called `names_on`.
///
/// # Errors
///
/// Returns what the agent is told. It names only the permissions that are missing (MCPOPTIONS-043).
pub(crate) fn check_permissions(needs: &[&'static AgentPermission], names_on: &BTreeSet<&'static str>) -> Result<(), String> {
    let missing: Vec<&AgentPermission> = needs.iter().copied().filter(|permission| !names_on.contains(permission.name)).collect();
    match missing.as_slice() {
        [] => Ok(()),
        [permission] => Err(permission_refusal(permission)),
        [permissions @ .., last] => {
            let first_names = permissions.iter().map(|permission| permission.name).collect::<Vec<_>>().join(", ");
            Err(agent_refusal(&format!(
                "It needs the permissions {first_names} and {}, which are off for AI agents. Only the user can turn them on, {PERMISSIONS_PLACE}.",
                last.name
            )))
        }
    }
}

/// Returns what an agent is told for whom something did not run because `permission` is off. [`CommandDispatcher::run`] says it by itself. A feature needs this
/// only where the command finds out in the background that it needs the permission, such as from what a file holds.
pub fn permission_refusal(permission: &AgentPermission) -> String {
    let name = permission.name;
    agent_refusal(&format!("It needs the permission {name}, which is off for AI agents. Only the user can turn it on, {PERMISSIONS_PLACE}."))
}

/// Returns what an agent is told about a command that is for the user only, for `reason` ([`CommandDispatcher::agent_needs`]).
pub fn agent_refusal(reason: &str) -> String {
    format!("This did not run. {reason}")
}

/// Returns the outcome message of a command labelled `label` that is disabled right now. It is not shown in the status
/// bar: a disabled control does nothing, silently (NAVHIST-033).
pub(crate) fn not_enabled_message(label: &str) -> String {
    format!("{} is disabled right now.", label.trim_end_matches("..."))
}

/// Returns the status bar message for `command`, which does nothing yet, with its obstacle when it names one.
fn not_implemented_message(command: &Command) -> String {
    let message = not_available_message(command.full_label());
    match command.obstacle {
        Some(obstacle) => format!("{message} {obstacle}"),
        None => message,
    }
}

/// Returns the status bar message for a command labelled `label` that does nothing yet.
pub(crate) fn not_available_message(label: &str) -> String {
    format!("{} is not available in Rustide yet.", label.trim_end_matches("..."))
}

#[cfg(test)]
#[path = "../tests/unit/command_dispatcher.rs"]
mod tests;
