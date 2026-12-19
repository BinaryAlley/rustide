//! The [`OptionsWindow`] type.

use std::collections::{BTreeMap, BTreeSet};

use gpui::{App, Global, Pixels, Size};
use rustide_commands::CommandOrigin;
use serde_json::{Value, json};

use crate::{
    AgentPermissionEntry, AgentPermissions, ModalDialog, SettingsRegistry, StatusMessage,
    agent_permissions::MCP_ENABLED,
    mcp_pages::DANGEROUS_ACTIONS_PAGE,
    options_contents::{ShownControl, ShownItem},
    options_dialog::OptionsDialog,
    options_registry::OptionsRegistry,
    options_tree::{OptionsNode, OptionsTree},
};

/// What is said when a command of the window runs while it is closed.
const CLOSED_MESSAGE: &str = "The Options window is not open.";

/// What is said when something has to wait until the window is closed (OPTIONS-005, OPTIONS-006).
const OPEN_MESSAGE: &str = "The Options window is open. Close it first.";

/// What the status bar says when OK changed a setting that takes effect after a restart (OPTIONS-042).
const RESTART_MESSAGE: &str = "Some changes take effect after Rustide is restarted.";

/// What is shown in place of the contents of a red entry (OPTIONS-032).
const NOT_AVAILABLE_NOTICE: &str = "These settings are not available in Rustide yet.";

/// The options window as state: whether it is open, what it shows and what the user has chosen in it. Its commands change it, its dialog draws it, and it is
/// all there is when Rustide runs without a window (OPTIONS-085).
///
/// What the user has chosen is kept here until OK, where nothing but the window sees it. Which entry is selected and which are expanded stay when the window
/// closes, until Rustide exits (OPTIONS-003, OPTIONS-021).
#[derive(Debug, Default)]
pub(crate) struct OptionsWindow {
    /// What there is only while the window is open.
    open: Option<OpenOptions>,
    /// The selected entry, once the window has been open.
    selected: Option<&'static str>,
    /// The entries that are expanded.
    expanded: BTreeSet<&'static str>,
    /// How large the window was last, if the user has seen it.
    size: Option<Size<Pixels>>,
}

/// What belongs to the options window while it is open.
#[derive(Debug, Default)]
struct OpenOptions {
    /// The values that the user has chosen and not confirmed, by the settings' names. A setting that was touched stays in here, also when it has its earlier
    /// value again, so that changes from elsewhere do not show (OPTIONS-043).
    chosen: BTreeMap<&'static str, Value>,
    /// The dialog that draws it, if there is a main window that it could open over.
    dialog: Option<ModalDialog>,
    /// Whether the user has seen the permissions for agents in it (MCPOPTIONS-034).
    has_shown_permissions: bool,
}

impl Global for OptionsWindow {}

impl OptionsWindow {
    /// Opens the window at the entry `page`, or where it was before. When it is open, it comes to the front and goes to `page`, if that is given (OPTIONS-002
    /// to OPTIONS-004).
    ///
    /// # Errors
    ///
    /// Returns that there is no entry `page`. Nothing has changed then.
    pub(crate) fn open(app: &mut App, page: Option<&str>) -> Result<(), String> {
        let tree = OptionsTree::of(app);
        let wanted = page.map(|id| tree.find(id).ok_or_else(|| unknown_entry(id))).transpose()?;
        let window = app.default_global::<Self>();
        if window.selected.is_none()
            && let Some(first) = tree.first_page()
        {
            window.expanded.extend(tree.ancestors(first.id));
        }
        let remembered = window.selected.and_then(|id| tree.find(id));
        if let Some(selected) = wanted.or(remembered).or_else(|| tree.first_page()) {
            window.selected = Some(selected.id);
        }
        if let Some(wanted) = wanted {
            window.expanded.extend(tree.ancestors(wanted.id));
        }
        if let Some(open) = &window.open {
            if let Some(dialog) = open.dialog {
                dialog.bring_to_front(app);
            }
            Self::note_shown_permissions(app);
            return Ok(());
        }
        window.open = Some(OpenOptions::default());
        let size = window.size;
        Self::note_shown_permissions(app);
        let dialog = OptionsDialog::open(size, app);
        if let Some(open) = &mut app.default_global::<Self>().open {
            open.dialog = dialog;
        }
        Ok(())
    }

    /// Selects the entry `id` and expands what it is in (OPTIONS-022).
    ///
    /// # Errors
    ///
    /// Returns that the window is closed or that there is no such entry.
    pub(crate) fn select(app: &mut App, id: &str) -> Result<(), String> {
        Self::check_open(app)?;
        let tree = OptionsTree::of(app);
        let selected = tree.find(id).ok_or_else(|| unknown_entry(id))?.id;
        let window = app.default_global::<Self>();
        window.selected = Some(selected);
        window.expanded.extend(tree.ancestors(selected));
        Self::note_shown_permissions(app);
        Ok(())
    }

    /// Expands the entry `id`, or collapses it unless `is_expanded`. What is selected stays (OPTIONS-022).
    ///
    /// # Errors
    ///
    /// Returns that the window is closed, that there is no such entry, or that nothing is inside it.
    pub(crate) fn set_expanded(app: &mut App, id: &str, is_expanded: bool) -> Result<(), String> {
        Self::check_open(app)?;
        let tree = OptionsTree::of(app);
        let entry = tree.find(id).ok_or_else(|| unknown_entry(id))?;
        if !entry.has_entries {
            return Err(format!("{} has nothing inside that could be expanded.", entry.name));
        }
        let expanded = &mut app.default_global::<Self>().expanded;
        if is_expanded {
            expanded.insert(entry.id);
        } else {
            expanded.remove(entry.id);
        }
        Ok(())
    }

    /// Switches the check box of the setting `name` on the page that is shown on, or off unless `is_on`. Nothing but the window changes before OK
    /// (OPTIONS-052).
    ///
    /// # Errors
    ///
    /// Returns that the window is closed, that the page does not have the setting, or that its check box is disabled.
    pub(crate) fn set_value(app: &mut App, name: &str, is_on: bool) -> Result<(), String> {
        Self::check_open(app)?;
        let items = Self::shown_items(app);
        let check_box = ShownItem::controls(&items).into_iter().find_map(|control| match control {
            ShownControl::CheckBox(check_box) => Some(check_box).filter(|shown| shown.declared.setting() == Some(name)),
            ShownControl::Button(_) => None,
        });
        let Some((check_box, setting)) = check_box.and_then(|shown| Some((shown, shown.declared.setting()?))) else {
            return Err(format!("The page that is shown has no setting named \"{}\".", shortened(name)));
        };
        if let Some(note) = check_box.declared.unneeded_note() {
            return Err(format!("\"{}\" cannot be changed. {note}", check_box.declared.label()));
        }
        if !check_box.is_enabled {
            return Err(format!("\"{}\" cannot be changed while the setting it depends on is off.", check_box.declared.label()));
        }
        if setting == MCP_ENABLED.name && check_box.value != Some(is_on) {
            // Each time MCP is switched on it starts without any dangerous action (MCPOPTIONS-015). What nobody has seen yet stays new when it is switched on.
            if is_on {
                Self::untick_leftover_permissions(app);
            } else {
                Self::tick_permissions(app, false);
            }
        }
        if let Some(open) = &mut app.default_global::<Self>().open {
            open.chosen.insert(setting, Value::Bool(is_on));
        }
        Ok(())
    }

    /// Ticks the boxes of all permissions for agents that something needs, or unticks them unless `is_on` (MCPOPTIONS-015, MCPOPTIONS-032). Like any other
    /// choice it waits for OK.
    pub(crate) fn tick_permissions(app: &mut App, is_on: bool) {
        if !is_on {
            Self::untick_leftover_permissions(app);
        }
        let needed = AgentPermissions::needed_names(app);
        Self::choose_permissions(app, is_on, |entry, _| needed.contains(entry.permission.name));
    }

    /// Unticks the boxes of the permissions that are on in the settings file, also of those that are not in force or that nothing needs.
    fn untick_leftover_permissions(app: &mut App) {
        Self::choose_permissions(app, false, |entry, read_app| SettingsRegistry::chosen_value(read_app, entry.setting) == Some(Value::Bool(true)));
    }

    /// Gives every permission that `is_meant` accepts the value `is_on` in the window.
    fn choose_permissions(app: &mut App, is_on: bool, is_meant: impl Fn(&AgentPermissionEntry, &App) -> bool) {
        let settings: Vec<&'static str> = AgentPermissions::entries(app).iter().filter(|entry| is_meant(entry, app)).map(|entry| entry.setting).collect();
        if let Some(open) = &mut app.default_global::<Self>().open {
            open.chosen.extend(settings.into_iter().map(|setting| (setting, Value::Bool(is_on))));
        }
    }

    /// Returns whether the box of the on/off setting `name` is ticked in the window: what the user has chosen, or else what is in force.
    pub(crate) fn is_ticked(app: &App, name: &str) -> bool {
        let open = app.try_global::<Self>().and_then(|window| window.open.as_ref());
        let chosen = open.and_then(|options| options.chosen.get(name).cloned());
        chosen.or_else(|| SettingsRegistry::value_in_force(app, name)) == Some(Value::Bool(true))
    }

    /// Closes the window and puts everything in force that the user has changed in it, all at once (OPTIONS-050).
    ///
    /// # Errors
    ///
    /// Returns that the window is closed.
    pub(crate) fn accept(app: &mut App) -> Result<(), String> {
        let seen = Self::seen_permissions(app);
        let mut changed = Self::close(app)?;
        for (setting, value) in seen {
            changed.entry(setting).or_insert(value);
        }
        // What agents may do is written also where it stays as it is: that says that the user has seen it, or takes back what is not in force.
        changed.retain(|name, value| {
            let is_written_anyway = SettingsRegistry::decides_about_agents(name) && SettingsRegistry::chosen_value(app, name).as_ref() != Some(value);
            is_written_anyway || SettingsRegistry::value_in_force(app, name).as_ref() != Some(value)
        });
        let declared = OptionsRegistry::settings(app);
        let needs_restart = changed.keys().any(|name| declared.get(name).is_some_and(|(_, setting)| setting.is_restart_required()));
        if !changed.is_empty() {
            SettingsRegistry::set_together(app, changed);
        }
        if needs_restart {
            StatusMessage::set(app, RESTART_MESSAGE);
        }
        Ok(())
    }

    /// Closes the window and drops everything that the user has changed in it (OPTIONS-051).
    ///
    /// # Errors
    ///
    /// Returns that the window is closed.
    pub(crate) fn cancel(app: &mut App) -> Result<(), String> {
        Self::close(app).map(drop)
    }

    /// Returns whether the window is open.
    pub(crate) fn is_open(app: &App) -> bool {
        app.try_global::<Self>().is_some_and(|window| window.open.is_some())
    }

    /// Checks that the window is closed, for what has to wait until it is, such as exiting (OPTIONS-006).
    ///
    /// # Errors
    ///
    /// Returns that it is open.
    pub(crate) fn check_closed(app: &App) -> Result<(), String> {
        if Self::is_open(app) { Err(OPEN_MESSAGE.to_owned()) } else { Ok(()) }
    }

    /// Checks that `origin` may open another dialog: an agent may not cover this window with one (OPTIONS-005).
    ///
    /// # Errors
    ///
    /// Returns that the window is open, and an agent wants the dialog.
    pub(crate) fn check_may_open_dialog(origin: CommandOrigin, app: &App) -> Result<(), String> {
        match origin {
            CommandOrigin::Agent(_) => Self::check_closed(app),
            CommandOrigin::User | CommandOrigin::Rustide => Ok(()),
        }
    }

    /// Remembers that the window is `size` large now, for the next time it opens (OPTIONS-014).
    pub(crate) fn remember_size(app: &mut App, size: Size<Pixels>) {
        app.default_global::<Self>().size = Some(size);
    }

    /// Returns the entry that is selected in `tree`.
    pub(crate) fn selected<'tree>(app: &App, tree: &'tree OptionsTree) -> Option<&'tree OptionsNode> {
        app.try_global::<Self>().and_then(|window| window.selected).and_then(|id| tree.find(id)).or_else(|| tree.first_page())
    }

    /// Returns the entry of `tree` whose contents are shown.
    pub(crate) fn page<'tree>(app: &App, tree: &'tree OptionsTree) -> Option<&'tree OptionsNode> {
        Self::selected(app, tree).and_then(|selected| tree.page_of(selected.id))
    }

    /// Returns the rows of `tree` that can be seen.
    pub(crate) fn rows<'tree>(app: &App, tree: &'tree OptionsTree) -> Vec<&'tree OptionsNode> {
        app.try_global::<Self>().map_or_else(Vec::new, |window| tree.rows(&window.expanded))
    }

    /// Returns whether the entry `id` is expanded.
    pub(crate) fn is_expanded(app: &App, id: &str) -> bool {
        app.try_global::<Self>().is_some_and(|window| window.expanded.contains(id))
    }

    /// Returns what is shown in place of the contents of `page`, if it has none to show.
    pub(crate) fn notice(page: &OptionsNode) -> Option<&'static str> {
        (!page.is_implemented).then_some(NOT_AVAILABLE_NOTICE)
    }

    /// Returns what is on the page that is shown; nothing while the window is closed or the page is red.
    pub(crate) fn shown_items(app: &App) -> Vec<ShownItem> {
        let Some(open) = app.try_global::<Self>().and_then(|window| window.open.as_ref()) else { return Vec::new() };
        let tree = OptionsTree::of(app);
        let page = Self::page(app, &tree).filter(|page| page.is_implemented);
        page.and_then(|page| OptionsRegistry::contents(app, page.id)).map_or_else(Vec::new, |contents| ShownItem::of(&contents, &open.chosen, app))
    }

    /// Returns the value of the state `options.window` (OPTIONS-083).
    pub(crate) fn state(app: &App) -> Value {
        if !Self::is_open(app) {
            return Value::Null;
        }
        let tree = OptionsTree::of(app);
        let entry_state = |node: &OptionsNode| {
            json!({
                "id": node.id,
                "name": node.name,
                "depth": node.depth,
                "isExpanded": node.has_entries.then(|| Self::is_expanded(app, node.id)),
                "isImplemented": node.is_implemented,
            })
        };
        let page = Self::page(app, &tree);
        json!({
            "selected": Self::selected(app, &tree).map(|node| node.id),
            "page": page.map(|node| node.id),
            "notice": page.and_then(Self::notice),
            "tree": tree.nodes().iter().map(entry_state).collect::<Vec<_>>(),
            "contents": Self::shown_items(app).iter().map(ShownItem::to_json).collect::<Vec<_>>(),
        })
    }

    /// Returns the value of the state `options.settings`: every registered setting, with what its page says about it when it is on one (OPTIONS-083).
    pub(crate) fn settings_state(app: &App) -> Value {
        let declared = OptionsRegistry::settings(app);
        let settings = SettingsRegistry::describe(app, |setting| {
            let name = setting.name();
            let (page, shown) = declared.get(name).map(|(page, shown)| (*page, *shown)).unzip();
            json!({
                "name": name,
                "page": page,
                "label": shown.map(|shown| shown.label()),
                "description": shown.and_then(|shown| shown.description()).unwrap_or_else(|| setting.description()),
                "value": SettingsRegistry::value_in_force(app, name),
                "default": setting.default_value(),
                "allowed": setting.allowed().to_json(),
                "requiresRestart": shown.is_some_and(|shown| shown.is_restart_required()),
                "isForUserOnly": SettingsRegistry::decides_about_agents(name) || !shown.is_some_and(|shown| shown.is_harmless()),
            })
        });
        Value::Array(settings)
    }

    /// Remembers that the user sees the permissions for agents, if the page that is shown has them.
    fn note_shown_permissions(app: &mut App) {
        let is_shown = !SettingsRegistry::is_loading(app) && Self::page(app, &OptionsTree::of(app)).is_some_and(|page| page.id == DANGEROUS_ACTIONS_PAGE);
        if is_shown && let Some(open) = &mut app.default_global::<Self>().open {
            open.has_shown_permissions = true;
        }
    }

    /// Returns the values of the permissions that the user has seen in the window and that something needs, which are written with OK (MCPOPTIONS-034).
    fn seen_permissions(app: &App) -> Vec<(&'static str, Value)> {
        if !app.try_global::<Self>().and_then(|window| window.open.as_ref()).is_some_and(|open| open.has_shown_permissions) {
            return Vec::new();
        }
        let needed = AgentPermissions::needed_names(app);
        let seen = AgentPermissions::entries(app).iter().filter(|entry| needed.contains(entry.permission.name));
        seen.map(|entry| (entry.setting, Value::Bool(Self::is_ticked(app, entry.setting)))).collect()
    }

    /// Closes the window and returns what the user has chosen in it.
    ///
    /// # Errors
    ///
    /// Returns that the window is closed.
    fn close(app: &mut App) -> Result<BTreeMap<&'static str, Value>, String> {
        Self::check_open(app)?;
        let open = app.default_global::<Self>().open.take().unwrap_or_default();
        if let Some(dialog) = open.dialog {
            dialog.close(app);
        }
        Ok(open.chosen)
    }

    /// Checks that the window is open.
    ///
    /// # Errors
    ///
    /// Returns that it is closed.
    fn check_open(app: &App) -> Result<(), String> {
        if Self::is_open(app) { Ok(()) } else { Err(CLOSED_MESSAGE.to_owned()) }
    }
}

/// Returns what is said when the options have no entry `id`.
fn unknown_entry(id: &str) -> String {
    format!("The options have no page named \"{}\".", shortened(id))
}

/// Returns `text` in a length that a message can show, whatever somebody has sent.
fn shortened(text: &str) -> String {
    text.chars().take(80).collect()
}
