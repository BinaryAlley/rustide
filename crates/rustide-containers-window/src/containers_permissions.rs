//! What AI agents need for the container engine (CONTAINERS-100, ADR 0006).

use gpui::App;
use rustide_commands::{AgentAccess, AgentPermission, CommandError, PermissionNeed};
use rustide_user_interface::{AgentPermissionEntry, AgentPermissions, GroupPlace, RUN_PROGRAMS};

/// The group of these permissions on the page MCP > Dangerous Actions.
const GROUP: &str = "Containers";

/// Starting and stopping containers, making new ones from images, and downloading images.
pub const RUN_CONTAINERS: AgentPermission = AgentPermission {
    name: "Run Containers",
    description: "Agents may start and stop containers, make new ones from images, and download images. A container runs programs on this computer with whatever its image and its settings give it, such as your files and your network.",
};

/// Removing containers and images, and pruning both.
pub const REMOVE_CONTAINERS_AND_IMAGES: AgentPermission = AgentPermission {
    name: "Remove Containers and Images",
    description: "Agents may remove containers and images, prune both, and give an image a name that another image had. The files and the log of a removed container are gone, and nothing brings them back.",
};

/// Reading what is inside a container or about it that can hold secrets.
pub const READ_CONTAINER_CONTENTS: AgentPermission = AgentPermission {
    name: "Read Container Contents",
    description: "Agents may read the values of a container's environment variables and labels, the paths of its mounts and volumes, how the layers of an image were made, and descriptions, logs and files. These can hold passwords and other private text, and they lie outside the solution's folder.",
};

/// The permissions with their places on the page.
const ENTRIES: [AgentPermissionEntry; 3] = [
    entry(RUN_CONTAINERS, 100, "mcp.allow-run-containers", "start and stop containers, which run programs on this computer"),
    entry(REMOVE_CONTAINERS_AND_IMAGES, 200, "mcp.allow-remove-containers-and-images", "remove containers and images, with everything in them"),
    entry(
        READ_CONTAINER_CONTENTS,
        300,
        "mcp.allow-read-container-contents",
        "read the environment, labels, mounts, volumes, layers, logs and files of containers and images, such as a password",
    ),
];

/// What agents need for a command that starts or stops containers.
pub(crate) const NEEDS_RUN_CONTAINERS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_CONTAINERS)]);

/// What agents need for a command that removes containers or images.
pub(crate) const NEEDS_REMOVE: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&REMOVE_CONTAINERS_AND_IMAGES)]);

/// What agents need for a command that runs a program of the user's choice in a container.
pub(crate) const NEEDS_RUN_PROGRAMS_IN_CONTAINERS: AgentAccess =
    AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&RUN_CONTAINERS)]);

/// Registers the permissions of this file. Read Container Contents is needed for reading alone: no command names it, and the state of the details asks
/// whether it is on (CONTAINERS-103).
///
/// # Errors
///
/// Returns the error of [`AgentPermissions::register`].
pub(crate) fn register_containers_permissions(app: &mut App) -> Result<(), CommandError> {
    ENTRIES.into_iter().try_for_each(|entry| AgentPermissions::register(app, entry))?;
    AgentPermissions::need_for_reading(app, &READ_CONTAINER_CONTENTS);
    Ok(())
}

/// Returns the entry of `permission` at `place` in the group, whose setting is `setting` and whose risk is `risk`.
const fn entry(permission: AgentPermission, place: u32, setting: &'static str, risk: &'static str) -> AgentPermissionEntry {
    AgentPermissionEntry { permission, group: GROUP, place: GroupPlace::new(place), setting, risk }
}
