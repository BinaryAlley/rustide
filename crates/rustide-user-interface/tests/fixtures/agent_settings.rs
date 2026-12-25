//! What the user has switched on for AI agents, for tests that work with agents: [`switch_mcp`], [`with_mcp_on`], [`switch_agent_permissions_on`]
//! and [`switch_agent_permissions_off`].

use gpui::App;
use serde_json::Value;

use crate::{AgentPermissions, SettingsRegistry, agent_permissions::MCP_ENABLED};

/// Switches MCP on or off, as the user does in the options window.
pub fn switch_mcp(app: &mut App, is_on: bool) {
    SettingsRegistry::set_together(app, [(MCP_ENABLED.name, Value::Bool(is_on))].into());
}

/// Returns `start`, which starts something that answers agents, with MCP switched on before it. Nothing is answered while MCP is off (MCPOPTIONS-011).
pub fn with_mcp_on<T>(start: impl FnOnce(&mut App) -> T) -> impl FnOnce(&mut App) -> T {
    |app| {
        switch_mcp(app, true);
        start(app)
    }
}

/// Switches the permissions called `names` on, as the user does in the options window. They stay on, also for what an agent's command leaves for later, which
/// [`crate::CommandDispatcher::run_with_permissions`] does not reach. They are in force while MCP is on.
pub fn switch_agent_permissions_on(app: &mut App, names: &[&str]) {
    switch_agent_permissions(app, names, true);
}

/// Switches the permissions called `names` off, as the user does in the options window.
pub fn switch_agent_permissions_off(app: &mut App, names: &[&str]) {
    switch_agent_permissions(app, names, false);
}

/// Switches the permissions called `names` on or off, all together.
fn switch_agent_permissions(app: &mut App, names: &[&str], is_on: bool) {
    let settings = AgentPermissions::entries(app).iter().filter(|entry| names.contains(&entry.permission.name)).map(|entry| entry.setting);
    let choices = settings.map(|setting| (setting, Value::Bool(is_on))).collect();
    SettingsRegistry::set_together(app, choices);
}
