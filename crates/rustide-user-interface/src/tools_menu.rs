//! The Tools menu (MENUBAR-033, MENUBAR-034) and its commands that do nothing yet.

use gpui::App;
use rustide_commands::{AgentAccess, Command, CommandError, CommandId, MenuItem};

use crate::{CommandDispatcher, SHOW_OPTIONS};

/// The Tools menu's commands that do nothing yet and are decided for agents.
const DECIDED: [&str; 2] = ["tools.create-guid", "tools.error-lookup"];

/// The Tools menu's commands that do nothing yet: identifier, label and shortcut text.
const TOOLS_NOT_IMPLEMENTED: [(&str, &str, Option<&str>); 11] = [
    ("tools.get-tools-and-features", "Get Tools and Features...", None),
    ("tools.manage-preview-features", "Manage Preview Features", None),
    ("tools.connect-to-database", "Connect to Database...", None),
    ("tools.connect-to-server", "Connect to Server...", None),
    ("tools.code-snippets-manager", "Code Snippets Manager...", Some("Ctrl+K, Ctrl+B")),
    ("tools.choose-toolbox-items", "Choose Toolbox Items...", None),
    ("tools.create-guid", "Create GUID", None),
    ("tools.error-lookup", "Error Lookup", None),
    ("tools.external-tools", "External Tools...", None),
    ("tools.import-and-export-settings", "Import and Export Settings...", None),
    ("tools.customize", "Customize...", None),
];

/// Registers the Tools menu's commands that do nothing yet.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_tools_menu_commands(app: &mut App) -> Result<(), CommandError> {
    for (id, label, shortcut) in TOOLS_NOT_IMPLEMENTED {
        let agent_access = if DECIDED.contains(&id) { AgentAccess::Harmless } else { AgentAccess::UNDECIDED };
        CommandDispatcher::register_placeholder(app, Command { shortcut, agent_access, ..Command::new(CommandId::new(id), label) })?;
    }
    Ok(())
}

/// Returns the rows of the Tools menu (MENUBAR-033).
pub(crate) fn tools_menu() -> Vec<MenuItem> {
    let command = |id: &'static str| MenuItem::Command(CommandId::new(id));
    let submenu = |label: &'static str| MenuItem::Submenu { label, items: Vec::new() };
    vec![
        command("tools.get-tools-and-features"),
        command("tools.manage-preview-features"),
        MenuItem::Separator,
        command("tools.connect-to-database"),
        command("tools.connect-to-server"),
        MenuItem::Separator,
        submenu("Database Server"),
        MenuItem::Separator,
        command("tools.code-snippets-manager"),
        MenuItem::Separator,
        command("tools.choose-toolbox-items"),
        MenuItem::Separator,
        submenu("NuGet Package Manager"),
        MenuItem::Separator,
        command("tools.create-guid"),
        command("tools.error-lookup"),
        command("tools.external-tools"),
        MenuItem::Separator,
        submenu("Theme"),
        submenu("Command Line"),
        command("tools.import-and-export-settings"),
        command("tools.customize"),
        MenuItem::Command(SHOW_OPTIONS),
    ]
}
