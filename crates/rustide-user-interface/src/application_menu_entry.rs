//! Rustide in the application menu of a Linux desktop, which takes the icon of its windows from there (MAINWIN-050).

use std::{mem, rc::Rc, time::Duration};

use gpui::{App, AppContext as _, Global};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandId, MenuCommandRow, MenuItem};
use rustide_platform::{DesktopEntry, DesktopEntryChange, DesktopEntryError};

use crate::{
    CommandDispatcher, GroupPlace, MenuGroup, RegistrationError, Setting, SettingsRegistry, StatusMessage, program_window_options::renew_program_name,
    register_menu_group, register_menu_group_rows,
};

/// Adds Rustide to the application menu of the desktop and keeps it there, or takes it away.
const SHOW_IN_APPLICATION_MENU: CommandId = CommandId::new("tools.show-in-application-menu");

/// The group of the Tools menu with the command.
const MENU_GROUP: &str = "tools.application-menu";

/// Whether Rustide keeps its entry in the application menu.
const KEEPS_ENTRY: Setting<bool> = Setting {
    name: "application-menu.keeps-entry",
    default: true,
    description: "Whether Rustide keeps an entry for itself, with its icon, in the application menu of a Linux desktop.",
};

/// Why no agent can run the command.
const USER_ONLY_REASON: &str = "Only the user can add Rustide to the application menu or take it away, because that changes files outside of the solution.";

/// How long after something was written the windows tell their name once more. A cache of icons looks for new ones only every five seconds, as the icon theme
/// specification says.
const SECOND_RENEWAL: Duration = Duration::from_secs(6);

/// The entry that this Rustide keeps. Without a window, and on other systems than Linux, there is none.
struct KeptEntry {
    /// The entry.
    entry: DesktopEntry,
    /// Whether it is being written or deleted.
    is_busy: bool,
    /// Whether the user has asked for that, and so is told how it went.
    was_asked_for: bool,
}

impl Global for KeptEntry {}

/// Registers the command that adds Rustide to the application menu or takes it away, its row in the Tools menu and its setting. The command works, and the row
/// is there, once [`keep_application_menu_entry`] was called.
///
/// # Errors
///
/// Returns why something could not be registered, which means that this was called twice.
pub fn register_application_menu_entry(app: &mut App) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &KEEPS_ENTRY).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    let command = Command::new(SHOW_IN_APPLICATION_MENU, "Show in Application Menu").with_agent_access(AgentAccess::UserOnly { reason: USER_ONLY_REASON });
    CommandDispatcher::register(app, command, Some(Rc::new(|_: &CommandArguments, handler_app: &mut App| change_choice(handler_app))))?;
    CommandDispatcher::set_enablement(app, SHOW_IN_APPLICATION_MENU, Rc::new(App::has_global::<KeptEntry>));
    register_menu_group(app, MenuGroup { id: MENU_GROUP, menu: &["Tools"], place: GroupPlace::new(750), items: Vec::new() })?;
    register_menu_group_rows(app, MENU_GROUP, Rc::new(menu_rows))
}

/// Keeps `entry` in the application menu from now on, unless the user does not want it there: in the background, once the settings were read. The desktop app
/// calls this once, when it starts with a window. Without an entry, as on every system but Linux, this does nothing.
pub fn keep_application_menu_entry(app: &mut App, entry: Option<DesktopEntry>) {
    let Some(entry) = entry else { return };
    app.set_global(KeptEntry { entry, is_busy: false, was_asked_for: false });
    let settings_read = SettingsRegistry::loaded(app);
    app.spawn(async move |task_app| {
        settings_read.await;
        task_app.update(|loaded_app| {
            if SettingsRegistry::get(loaded_app, &KEEPS_ENTRY) {
                follow_choice(loaded_app);
            }
        });
    })
    .detach();
}

/// Returns the row of the Tools menu, with a check mark while Rustide keeps the entry, or none where there is no such menu.
fn menu_rows(app: &App) -> Vec<MenuItem> {
    let row = || MenuItem::CommandRow(MenuCommandRow::new(SHOW_IN_APPLICATION_MENU).with_check_mark(SettingsRegistry::get(app, &KEEPS_ENTRY)));
    app.has_global::<KeptEntry>().then(row).into_iter().collect()
}

/// Adds Rustide to the application menu when it does not keep an entry there, and takes it away otherwise.
///
/// # Errors
///
/// Returns that this Rustide keeps no entry anywhere.
fn change_choice(app: &mut App) -> Result<(), String> {
    if !app.has_global::<KeptEntry>() {
        return Err("Rustide adds itself to an application menu only on Linux, and only with a window.".to_owned());
    }
    app.global_mut::<KeptEntry>().was_asked_for = true;
    let is_wanted = SettingsRegistry::get(app, &KEEPS_ENTRY);
    SettingsRegistry::set(app, &KEEPS_ENTRY, !is_wanted);
    follow_choice(app);
    Ok(())
}

/// Writes or deletes the entry in the background, as the user has chosen. While that is under way already, it looks at the choice again at its end.
fn follow_choice(app: &mut App) {
    if !app.has_global::<KeptEntry>() || mem::replace(&mut app.global_mut::<KeptEntry>().is_busy, true) {
        return;
    }
    let entry = app.global::<KeptEntry>().entry.clone();
    let is_wanted = SettingsRegistry::get(app, &KEEPS_ENTRY);
    let work = app.background_spawn(async move { if is_wanted { entry.add() } else { entry.remove() } });
    app.spawn(async move |task_app| {
        let result = work.await;
        let is_new = is_wanted && matches!(result, Ok(DesktopEntryChange::Changed));
        task_app.update(|finished_app| finish(finished_app, is_wanted, &result));
        if is_new {
            task_app.update(renew_names);
            task_app.background_executor().timer(SECOND_RENEWAL).await;
            task_app.update(renew_names);
        }
    })
    .detach();
}

/// Takes note that the entry was written, or deleted unless it `was_wanted`, with this `result`. The user is told about it only after asking for it.
fn finish(app: &mut App, was_wanted: bool, result: &Result<DesktopEntryChange, DesktopEntryError>) {
    app.global_mut::<KeptEntry>().is_busy = false;
    if let Err(error) = result {
        tracing::info!(?error, was_wanted, "the entry in the application menu stays as it is");
    }
    if SettingsRegistry::get(app, &KEEPS_ENTRY) != was_wanted {
        follow_choice(app);
        return;
    }
    if mem::take(&mut app.global_mut::<KeptEntry>().was_asked_for) {
        let message = match (result, was_wanted) {
            (Ok(_), true) => "Rustide is in the application menu.".to_owned(),
            (Ok(_), false) => "Rustide is not in the application menu any more.".to_owned(),
            (Err(error), true) => format!("Rustide could not be added to the application menu: {error}."),
            (Err(error), false) => format!("Rustide could not be taken out of the application menu: {error}."),
        };
        StatusMessage::set(app, message);
    }
}

/// Lets every open window tell the desktop its name anew.
fn renew_names(app: &mut App) {
    for window in app.windows() {
        if window.update(app, |_, renewed, _| renew_program_name(renewed)).is_err() {
            tracing::debug!("a window closed before it could tell its name anew");
        }
    }
}
