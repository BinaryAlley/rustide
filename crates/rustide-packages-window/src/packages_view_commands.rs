//! The commands that only the drawn window needs (NUGET-071), the setting of the note about licenses, and what the drawing keeps of a window.

use std::{mem, rc::Rc};

use gpui::{App, Context, Entity, Global};
use rustide_commands::{AgentAccess, Command, CommandError, CommandId, CommandOrigin, CommandParameter, ParameterKind, PermissionNeed};
use rustide_theme::Theme;
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, RUN_PROGRAMS, RegistrationError, Setting, SettingsRegistry, StatusMessage, WebPages, share_argument,
};

use crate::{
    packages_commands::{acting, argument, register},
    packages_service::PackagesService,
    packages_window::PackagesWindow,
};

/// Divides the width between the list and the details.
pub(crate) const MOVE_SPLITTER: CommandId = CommandId::new("packages.move-splitter");
/// Opens a page of the web.
pub(crate) const OPEN_LINK: CommandId = CommandId::new("packages.open-link");
/// Hides the note about licenses for good.
pub(crate) const HIDE_LICENSE_NOTE: CommandId = CommandId::new("packages.hide-license-note");
/// Goes to the search box.
const FOCUS_SEARCH: CommandId = CommandId::new("packages.focus-search");

/// Adds the package to the project.
pub(crate) const INSTALL: CommandId = CommandId::new("packages.install");
/// Gives the project another version of the package.
pub(crate) const UPDATE: CommandId = CommandId::new("packages.update");
/// Takes the package from the project.
pub(crate) const UNINSTALL: CommandId = CommandId::new("packages.uninstall");
/// Updates every package that is checked.
pub(crate) const UPDATE_CHECKED: CommandId = CommandId::new("packages.update-checked");
/// The check box Show preview window.
pub(crate) const TOGGLE_PREVIEW: CommandId = CommandId::new("packages.toggle-preview");

/// The name of the window for the shortcuts that count only in it.
pub(crate) const PACKAGES_KEY_CONTEXT: &str = "Packages";

/// Whether the note about licenses stands below the list (NUGET-083).
pub(crate) const SHOW_LICENSE_NOTE: Setting<bool> = Setting {
    name: "packages.show-license-note",
    default: true,
    description: "Whether the NuGet windows show the note that each package comes with a license from its owner.",
};

/// The input of [`MOVE_SPLITTER`].
const SHARE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "share",
    description: "The part of the width that the list has, between 0 and 1. It has to be given.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The input of [`OPEN_LINK`].
const ADDRESS_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "address",
    description: "The whole address of the page, with http or https. It has to be given.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// What the drawing keeps of a window, and commands change.
#[derive(Debug)]
pub(crate) struct PackagesDrawing {
    /// The part of the width that the list has.
    pub(crate) list_share: f32,
    /// Whether the user has asked for the search box since the window was drawn last.
    pub(crate) wants_search_focus: bool,
}

impl PackagesDrawing {
    /// Returns what a new window has.
    pub(crate) fn new() -> Self {
        Self { list_share: Theme::dark().metrics.packages_list_fraction, wants_search_focus: false }
    }

    /// Returns whether the user has asked for the search box since this was asked last.
    pub(crate) const fn take_search_focus_wish(&mut self) -> bool {
        mem::replace(&mut self.wants_search_focus, false)
    }
}

/// The service whose window the commands act on.
struct DrawnService(Entity<PackagesService>);

impl Global for DrawnService {}

/// Returns whether the commands act on `window` now.
pub(crate) fn is_window_in_front(window: &Entity<PackagesWindow>, app: &App) -> bool {
    app.try_global::<DrawnService>().is_some_and(|drawn| drawn.0.read(app).current() == Some(window))
}

/// Registers the setting of the note.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateSetting`] when it is registered already.
pub(crate) fn register_view_settings(app: &mut App) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &SHOW_LICENSE_NOTE).map_err(|name| RegistrationError::DuplicateSetting { name })
}

/// Registers the commands, which act on the window of `service` that was in front last.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is registered already.
pub(crate) fn register_view_commands(app: &mut App, service: &Entity<PackagesService>) -> Result<(), CommandError> {
    app.set_global(DrawnService(service.clone()));
    let divide = acting(service, |this, arguments, context| {
        this.drawing_mut().list_share = share_argument(arguments)?;
        context.notify();
        Ok(())
    });
    register(app, Command::new(MOVE_SPLITTER, "Move NuGet Splitter").with_parameters(SHARE_PARAMETERS), divide)?;
    let focus = acting(service, |this, _, context: &mut Context<'_, PackagesWindow>| {
        // The keyboard belongs to the user, so an agent moves nothing.
        this.drawing_mut().wants_search_focus = CommandDispatcher::origin(context) == CommandOrigin::User;
        context.notify();
        Ok(())
    });
    let in_window = Command::new(FOCUS_SEARCH, "Go To Search of NuGet Window").with_shortcut("Ctrl+L");
    register(app, in_window.with_shortcut_context(PACKAGES_KEY_CONTEXT).with_preferred_context(PACKAGES_KEY_CONTEXT), focus)?;
    let hide: CommandHandler = Rc::new(|_, handler_app| {
        SettingsRegistry::set(handler_app, &SHOW_LICENSE_NOTE, false);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(HIDE_LICENSE_NOTE, "Hide NuGet License Note"), Some(hide))?;
    let open: CommandHandler = Rc::new(|arguments, handler_app| {
        let opening = WebPages::open(handler_app, argument(arguments, "address")?)?;
        handler_app
            .spawn(async move |task_app| {
                if let Err(error) = opening.await {
                    task_app.update(|update_app| StatusMessage::set(update_app, format!("The page cannot be opened: {error}.")));
                }
            })
            .detach();
        Ok(())
    });
    let access = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);
    CommandDispatcher::register(app, Command::new(OPEN_LINK, "Open Page of Package").with_parameters(ADDRESS_PARAMETERS).with_agent_access(access), Some(open))
}
