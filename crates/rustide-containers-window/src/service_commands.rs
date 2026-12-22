//! What the commands of the Containers window do, and when each can run (CONTAINERS-052, CONTAINERS-120).

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{Command, CommandArguments, CommandId};
use rustide_user_interface::{
    CommandDispatcher, CommandEnablement, CommandHandler, MaybeStartingCommandHandler, RegistrationError, StartingCommandHandler, StatePart, StateRegistry,
};

use crate::{
    container_entry::ContainerEntry,
    containers_service::ContainersService,
    detail_tab::DetailTab,
    list_tab::ListTab,
    read_status::ReadStatus,
    selection::Selection,
    service_state::{DETAILS_STATE, WINDOW_STATE},
    window_commands::{
        CLEAR_LOGS, COLLAPSE_ALL, CONTAINER_ARGUMENT, COPY_FULL_TAG, GROUP_ARGUMENT, IMAGE_ARGUMENT, PRUNE, PRUNE_IMAGES, REFRESH, REFRESH_LOGS, REMOVE,
        REMOVE_IMAGE, SELECT_CONTAINER, SELECT_GROUP, SELECT_IMAGE, SHOW_ALL_CONTAINERS, SHOW_CONTAINERS, SHOW_IMAGES, START, STOP, TOGGLE_GROUP,
        window_commands,
    },
};

/// What a command of the window does with the service.
type Work<Outcome> = fn(&mut ContainersService, &CommandArguments, &mut Context<'_, ContainersService>) -> Result<Outcome, String>;

/// What runs when a command of the window runs.
type Handling<Outcome> = Rc<dyn Fn(&CommandArguments, &mut App) -> Result<Outcome, String>>;

/// What a command of the window is registered with.
enum Handler {
    /// It changes what the window shows, or starts a read.
    Plain(CommandHandler),
    /// It starts an action.
    Starting(StartingCommandHandler),
    /// It starts an action, or asks first.
    MaybeStarting(MaybeStartingCommandHandler),
    /// Rustide does not have it yet (CONTAINERS-122).
    NotImplemented,
}

/// Registers every command of the window but the one that shows it, each with what it does to `service` and with when it can run. A command whose behavior
/// Rustide does not have yet is registered as not implemented, with what an AI agent needs for it all the same (CONTAINERS-101).
///
/// # Errors
///
/// Returns the error of the registration when a command is registered already.
pub(crate) fn register_service_commands(app: &mut App, service: &Entity<ContainersService>) -> Result<(), RegistrationError> {
    for command in window_commands() {
        let id = command.id;
        match handler_of(id, service) {
            Handler::Plain(handler) => CommandDispatcher::register(app, command, Some(handler))?,
            Handler::Starting(handler) => CommandDispatcher::register_starting(app, command, handler)?,
            Handler::MaybeStarting(handler) => CommandDispatcher::register_maybe_starting(app, command, handler)?,
            Handler::NotImplemented => CommandDispatcher::register(app, Command::not_implemented(command), None)?,
        }
        if let Some(is_enabled) = enablement_of(id) {
            let reading = service.clone();
            let enablement: CommandEnablement = Rc::new(move |enabled_app| is_enabled(reading.read(enabled_app)));
            CommandDispatcher::set_enablement(app, id, enablement);
        }
    }
    Ok(())
}

/// Registers the two states of the window, which give what `service` shows (CONTAINERS-121).
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateState`] when a state is registered already.
pub(crate) fn register_service_states(app: &mut App, service: &Entity<ContainersService>) -> Result<(), RegistrationError> {
    let (window, details) = (service.clone(), service.clone());
    StateRegistry::register_long(
        app,
        WINDOW_STATE,
        "The left pane of the Containers window: the selected list tab, the toolbar with what is enabled, whether the list was read from the container engine or why not, the groups and rows of the list from top to bottom with the identifier, name, image and state of each container or the identifier and whole name of each image, the selected row, and the last actions with their numbers and how they ended. Its list is `rows`.",
        Rc::new(move |reader_app: &App, part: StatePart| window.read(reader_app).window_state(reader_app, part)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    StateRegistry::register_long(
        app,
        DETAILS_STATE,
        "The right pane of the Containers window: the detail tabs, the selected one, the container or image it is about, whether its content was read or why not, its columns and its rows. The values of environment variables, the text of Details and the lines of a log are given only while Read Container Contents is on; `withheld` says when they are left out. Its list is `rows`.",
        Rc::new(move |reader_app: &App, part: StatePart| details.read(reader_app).details_state(reader_app, part)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}

/// Returns what the command `id` is registered with.
fn handler_of(id: CommandId, service: &Entity<ContainersService>) -> Handler {
    let plain = |work: Work<()>| Handler::Plain(handler(service, work));
    let tab = DetailTab::of(ListTab::Containers).iter().chain(DetailTab::of(ListTab::Images)).find(|tab| tab.command() == id);
    match (id, tab) {
        (_, Some(DetailTab::Environment)) => plain(|this, _, context| this.select_detail_tab(DetailTab::Environment, context)),
        (_, Some(DetailTab::Labels)) => plain(|this, _, context| this.select_detail_tab(DetailTab::Labels, context)),
        (_, Some(DetailTab::Ports)) => plain(|this, _, context| this.select_detail_tab(DetailTab::Ports, context)),
        (_, Some(DetailTab::Volumes)) => plain(|this, _, context| this.select_detail_tab(DetailTab::Volumes, context)),
        (_, Some(DetailTab::Logs)) => plain(|this, _, context| this.select_detail_tab(DetailTab::Logs, context)),
        (_, Some(DetailTab::Details)) => plain(|this, _, context| this.select_detail_tab(DetailTab::Details, context)),
        (_, Some(DetailTab::Layers)) => plain(|this, _, context| this.select_detail_tab(DetailTab::Layers, context)),
        (SHOW_CONTAINERS, None) => plain(|this, _, context| {
            this.select_list_tab(ListTab::Containers, context);
            Ok(())
        }),
        (SHOW_IMAGES, None) => plain(|this, _, context| {
            this.select_list_tab(ListTab::Images, context);
            Ok(())
        }),
        (REFRESH, None) => plain(|this, _, context| {
            this.refresh(context);
            Ok(())
        }),
        (SELECT_CONTAINER, None) => plain(|this, arguments, context| {
            let container = this.container_for(Some(required(arguments, CONTAINER_ARGUMENT)?))?.id.clone();
            this.select(ListTab::Containers, Some(Selection::Container(container)), context);
            Ok(())
        }),
        (SELECT_IMAGE, None) => plain(|this, arguments, context| {
            let entry = this.image_for(Some(required(arguments, IMAGE_ARGUMENT)?))?;
            let selection = Selection::Image { id: entry.id.clone(), reference: entry.reference.clone() };
            this.select(ListTab::Images, Some(selection), context);
            Ok(())
        }),
        (SELECT_GROUP, None) => plain(|this, arguments, context| this.select_group(required(arguments, GROUP_ARGUMENT)?, context)),
        (TOGGLE_GROUP, None) => plain(|this, arguments, context| this.toggle_group(required(arguments, GROUP_ARGUMENT)?, context)),
        (COLLAPSE_ALL, None) => plain(|this, _, context| {
            this.collapse_all(context);
            Ok(())
        }),
        (START, None) => Handler::Starting(handler(service, |this, arguments, context| this.start(arguments.get(CONTAINER_ARGUMENT), context))),
        (STOP, None) => Handler::Starting(handler(service, |this, arguments, context| this.stop(arguments.get(CONTAINER_ARGUMENT), context))),
        (REMOVE, None) => Handler::MaybeStarting(handler(service, |this, arguments, context| this.remove(arguments.get(CONTAINER_ARGUMENT), context))),
        (REMOVE_IMAGE, None) => Handler::MaybeStarting(handler(service, |this, arguments, context| this.remove_image(arguments.get(IMAGE_ARGUMENT), context))),
        (PRUNE, None) => Handler::MaybeStarting(handler(service, |this, _, context| this.prune_containers(context))),
        (PRUNE_IMAGES, None) => Handler::MaybeStarting(handler(service, |this, _, context| this.prune_images(context))),
        (COPY_FULL_TAG, None) => plain(|this, arguments, context| this.copy_full_tag(arguments.get(IMAGE_ARGUMENT), context)),
        // All containers are shown always: the other filter is not built (CONTAINERS-050).
        (SHOW_ALL_CONTAINERS, None) => plain(|_, _, _| Ok(())),
        (REFRESH_LOGS, None) => plain(|this, _, context| this.refresh_log(context)),
        (CLEAR_LOGS, None) => plain(|this, _, context| this.clear_log(context)),
        (_, Some(DetailTab::Files) | None) => Handler::NotImplemented,
    }
}

/// Returns when the command `id` can run without arguments, or `None` for one that always can (CONTAINERS-052).
fn enablement_of(id: CommandId) -> Option<fn(&ContainersService) -> bool> {
    Some(match id {
        START => |service| service.is_idle() && service.selected_container().is_some_and(ContainerEntry::can_start),
        STOP => |service| service.is_idle() && service.selected_container().is_some_and(ContainerEntry::can_stop),
        REMOVE => |service| service.is_idle() && service.selected_container().is_some(),
        REMOVE_IMAGE => |service| service.is_idle() && service.selected_image().is_some(),
        PRUNE => |service| service.is_idle() && service.has_list(ListTab::Containers),
        PRUNE_IMAGES => |service| service.is_idle() && service.has_list(ListTab::Images),
        COPY_FULL_TAG => |service| service.selected_image().is_some(),
        REFRESH => |service| service.list_status(service.list_tab) != ReadStatus::NotRead,
        COLLAPSE_ALL => |service| service.has_list(service.list_tab),
        REFRESH_LOGS | CLEAR_LOGS => ContainersService::is_log_shown,
        _ => return None,
    })
}

/// Returns the handler that does `work` with `service`.
fn handler<Outcome: 'static>(service: &Entity<ContainersService>, work: Work<Outcome>) -> Handling<Outcome> {
    let service = service.clone();
    Rc::new(move |arguments, handler_app| service.update(handler_app, |this, context| work(this, arguments, context)))
}

/// Returns the argument `name` of `arguments`, which the command cannot do without.
fn required<'arguments>(arguments: &'arguments CommandArguments, name: &str) -> Result<&'arguments str, String> {
    arguments.get(name).ok_or_else(|| format!("The argument {name} is missing."))
}
