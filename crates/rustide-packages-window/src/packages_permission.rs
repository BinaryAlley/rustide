//! What AI agents need for the package sources (NUGET-043, ADR 0006).

use gpui::App;
use rustide_commands::{AgentAccess, AgentPermission, CommandError, PermissionNeed};
use rustide_user_interface::{AgentPermissionEntry, AgentPermissions, GroupPlace, RUN_PROGRAMS};

/// Asking the package sources, such as nuget.org, about anything.
pub const ASK_PACKAGE_SOURCES: AgentPermission = AgentPermission {
    name: "Ask Package Sources",
    description: "Agents may search the package sources, such as nuget.org, and load versions, details, texts and pictures of packages from them. What an agent searches for leaves this computer, and nobody can take it back. Agents also read what you have searched for in the NuGet windows and what was found.",
};

/// What agents need for a command that asks the sources, or tells what they have answered.
pub(crate) const NEEDS_SOURCES: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&ASK_PACKAGE_SOURCES)]);

/// What agents need for a command that changes the packages of a project: a package can bring code that runs in the build.
pub(crate) const NEEDS_CHANGES: AgentAccess =
    AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&ASK_PACKAGE_SOURCES)]);

/// Registers the permission, which is off until the user switches it on.
///
/// # Errors
///
/// Returns the error of [`AgentPermissions::register`].
pub(crate) fn register_packages_permission(app: &mut App) -> Result<(), CommandError> {
    let entry = AgentPermissionEntry {
        permission: ASK_PACKAGE_SOURCES,
        group: "Packages",
        place: GroupPlace::new(100),
        setting: "mcp.allow-ask-package-sources",
        risk: "ask package sources such as nuget.org, which sends them what an agent looks for",
    };
    AgentPermissions::register(app, entry)?;
    AgentPermissions::need_for_reading(app, &ASK_PACKAGE_SOURCES);
    Ok(())
}
