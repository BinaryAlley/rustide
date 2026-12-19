//! The section MCP of the options window: its two pages, which show the switch for AI agents and what they may do (specs/options/mcp-page.md).

use std::rc::Rc;

use gpui::{App, SharedString};
use serde_json::Value;

use crate::{
    AgentAcceptance, AgentConnections, AgentPermissions, CommandDispatcher, GroupPlace, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting,
    OptionsText, RegistrationError, SettingsRegistry,
    agent_permissions::MCP_ENABLED,
    mcp_commands::{DISABLE_ALL_PERMISSIONS, ENABLE_ALL_PERMISSIONS, SHOW_AGENT_RISKS},
    options_window::OptionsWindow,
    register_options_entry, register_options_page,
};

/// The identifier of the section.
const SECTION: &str = "mcp";

/// The identifier of the page with the main switch.
pub(crate) const GENERAL_PAGE: &str = "mcp.general";

/// The identifier of the page with the permissions.
pub(crate) const DANGEROUS_ACTIONS_PAGE: &str = "mcp.dangerous-actions";

/// What the pages show before the settings file was read (MCPOPTIONS-045).
const LOADING: &str = "Loading...";

/// What agents are and can always do.
const INTRODUCTION: &str = "AI agents can work in Rustide through MCP, the Model Context Protocol. They can read what Rustide shows and edit your documents.";

/// What the main switch does.
const SWITCH_DESCRIPTION: &str = "While this is off, Rustide accepts no AI agent at all. Once it is on, programs on this computer that run under your account can connect, and an icon in the status bar shows it. Dangerous actions stay off until you allow them on the next page. Switching this off disconnects all agents and switches all dangerous actions off again.";

/// Which files agents may use.
const FILES: &str = "Agents may open files in the folder of the open solution, and in the folders that were named when the agent was set up.";

/// What the dangerous actions are.
const DANGER_INTRODUCTION: &str = "These actions can lose your work, reach other people or run programs. AI agents can take them only if you allow it here; what you do yourself is not affected.";

/// What is said while the main switch is not ticked (MCPOPTIONS-015).
const SWITCH_ON_FIRST: &str = "Switch on MCP first, on the page General.";

/// What the description of a permission ends with that nothing needs (MCPOPTIONS-025).
const NOT_NEEDED: &str = "Nothing in Rustide needs this yet.";

/// What switching something off does to what is under way.
const STOPPING_NOTE: &str = "Switching something off stops new actions at once. What an agent has already started goes on until it ends or you stop it.";

/// What the switches cannot do.
const LIMITS_NOTE: &str =
    "These switches limit what agents do through Rustide. They cannot stop an agent that runs programs in another way, for example in a terminal of its own.";

/// What stands beside the link to the manual until there is one.
const MANUAL_NOTE: &str = "This part of the manual is not written yet.";

/// Registers the section and its pages.
///
/// # Errors
///
/// Returns the error of [`register_options_page`].
pub(crate) fn register_mcp_pages(app: &mut App) -> Result<(), RegistrationError> {
    let entry = |id: &'static str, name: &'static str, parent: Option<&'static str>, place: u32| OptionsEntry {
        id,
        name,
        parent,
        place: Some(GroupPlace::new(place)),
        search_words: &["AI", "agents", "permissions", "Model Context Protocol"],
    };
    register_options_entry(app, entry(SECTION, "MCP", None, 100))?;
    let general = vec![text(INTRODUCTION), OptionsItem::Following(Rc::new(general_items))];
    register_options_page(app, OptionsPage { entry: entry(GENERAL_PAGE, "General", Some(SECTION), 100), contents: general })?;
    let dangerous_actions = vec![text(DANGER_INTRODUCTION), OptionsItem::Following(Rc::new(permission_items))];
    register_options_page(app, OptionsPage { entry: entry(DANGEROUS_ACTIONS_PAGE, "Dangerous Actions", Some(SECTION), 200), contents: dangerous_actions })
}

/// Returns the page General below its introduction (MCPOPTIONS-010).
fn general_items(app: &App) -> Vec<OptionsItem> {
    let mut connection_items = if SettingsRegistry::is_loading(app) {
        vec![text(LOADING)]
    } else {
        let switch = OptionsSetting::of_mcp_section(MCP_ENABLED.name, "Let AI agents work in Rustide (MCP)").with_description(SWITCH_DESCRIPTION);
        vec![OptionsItem::Setting(switch)]
    };
    if let AgentAcceptance::Failed(reason) = AgentConnections::acceptance(app) {
        connection_items.push(OptionsItem::Text(OptionsText::Following(Rc::new(move |_| SharedString::from(reason.clone())))));
    }
    connection_items.push(OptionsItem::Text(OptionsText::Following(Rc::new(|text_app| AgentConnections::sentence(text_app).into()))));
    vec![group("MCP", connection_items), group("Files", vec![text(FILES)])]
}

/// Returns the page Dangerous Actions below its introduction (MCPOPTIONS-020).
fn permission_items(app: &App) -> Vec<OptionsItem> {
    if SettingsRegistry::is_loading(app) {
        return vec![text(LOADING)];
    }
    let mut items = Vec::new();
    if !OptionsWindow::is_ticked(app, MCP_ENABLED.name) {
        items.push(text(SWITCH_ON_FIRST));
    }
    items.push(OptionsItem::Button { label: "Enable All", command: ENABLE_ALL_PERMISSIONS });
    items.push(OptionsItem::Button { label: "Disable All", command: DISABLE_ALL_PERMISSIONS });
    items.extend(permission_groups(app));
    items.extend([text(STOPPING_NOTE), text(LIMITS_NOTE), OptionsItem::Link { label: "Risks of AI agents, in the user manual", command: SHOW_AGENT_RISKS }]);
    if !CommandDispatcher::is_implemented(app, SHOW_AGENT_RISKS) {
        items.push(text(MANUAL_NOTE));
    }
    items
}

/// Returns the check boxes of all permissions, in their groups (MCPOPTIONS-022).
fn permission_groups(app: &App) -> Vec<OptionsItem> {
    let needed = AgentPermissions::needed_names(app);
    let entries = AgentPermissions::entries(app);
    let was_seen = |setting: &str| SettingsRegistry::chosen_value(app, setting).is_some_and(|value| value != Value::Null);
    // On the very first visit all are new, and the word would say nothing (MCPOPTIONS-033).
    let is_first_visit = !entries.iter().any(|entry| was_seen(entry.setting));
    let mut groups = Vec::new();
    for in_group in entries.chunk_by(|first, second| first.group == second.group) {
        let settings = in_group.iter().map(|entry| {
            let is_needed = needed.contains(entry.permission.name);
            let setting = OptionsSetting::of_mcp_section(entry.setting, entry.permission.name)
                .beside(&MCP_ENABLED)
                .with_description(entry.permission.description)
                .marked_as_new(is_needed && !is_first_visit && !was_seen(entry.setting));
            OptionsItem::Setting(if is_needed { setting } else { setting.not_needed(NOT_NEEDED) })
        });
        groups.push(group(in_group.first().map_or("", |entry| entry.group), settings.collect()));
    }
    groups
}

/// Returns `text` as an item.
const fn text(text: &'static str) -> OptionsItem {
    OptionsItem::Text(OptionsText::Fixed(text))
}

/// Returns `items` in a frame with the heading `name`.
const fn group(name: &'static str, items: Vec<OptionsItem>) -> OptionsItem {
    OptionsItem::Group { heading: Some(OptionsHeading::Text(name)), items }
}
