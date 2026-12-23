//! The commands of the Containers window (CONTAINERS-050, CONTAINERS-051, CONTAINERS-120) and what AI agents need for each (CONTAINERS-101).

use rustide_commands::{Command, CommandId, CommandParameter, ParameterKind};

use crate::containers_permissions::{NEEDS_REMOVE, NEEDS_RUN_CONTAINERS, NEEDS_RUN_PROGRAMS_IN_CONTAINERS};

/// View > Other Windows > Containers (CONTAINERS-001).
pub(crate) const SHOW_CONTAINERS_WINDOW: CommandId = CommandId::new("view.containers");
/// The list tab Containers.
pub(crate) const SHOW_CONTAINERS: CommandId = CommandId::new("containers.show-containers");
/// The list tab Images.
pub(crate) const SHOW_IMAGES: CommandId = CommandId::new("containers.show-images");
/// The detail tab Environment.
pub(crate) const SHOW_ENVIRONMENT: CommandId = CommandId::new("containers.show-environment");
/// The detail tab Labels.
pub(crate) const SHOW_LABELS: CommandId = CommandId::new("containers.show-labels");
/// The detail tab Ports.
pub(crate) const SHOW_PORTS: CommandId = CommandId::new("containers.show-ports");
/// The detail tab Volumes.
pub(crate) const SHOW_VOLUMES: CommandId = CommandId::new("containers.show-volumes");
/// The detail tab Files, which is out of scope (CONTAINERS-085).
pub(crate) const SHOW_FILES: CommandId = CommandId::new("containers.show-files");
/// The detail tab Logs.
pub(crate) const SHOW_LOGS: CommandId = CommandId::new("containers.show-logs");
/// The detail tab Details.
pub(crate) const SHOW_DETAILS: CommandId = CommandId::new("containers.show-details");
/// The detail tab Layers.
pub(crate) const SHOW_LAYERS: CommandId = CommandId::new("containers.show-layers");
/// Refresh (CONTAINERS-060).
pub(crate) const REFRESH: CommandId = CommandId::new("containers.refresh");
/// Selects a container (CONTAINERS-120).
pub(crate) const SELECT_CONTAINER: CommandId = CommandId::new("containers.select-container");
/// Selects an image (CONTAINERS-120).
pub(crate) const SELECT_IMAGE: CommandId = CommandId::new("containers.select-image");
/// Selects a group, as a click on its row does (CONTAINERS-024).
pub(crate) const SELECT_GROUP: CommandId = CommandId::new("containers.select-group");
/// Opens or closes a group (CONTAINERS-120).
pub(crate) const TOGGLE_GROUP: CommandId = CommandId::new("containers.toggle-group");
/// Collapse All (CONTAINERS-069).
pub(crate) const COLLAPSE_ALL: CommandId = CommandId::new("containers.collapse-all");
/// Start (CONTAINERS-061).
pub(crate) const START: CommandId = CommandId::new("containers.start");
/// Stop (CONTAINERS-062).
pub(crate) const STOP: CommandId = CommandId::new("containers.stop");
/// Remove of a container (CONTAINERS-063).
pub(crate) const REMOVE: CommandId = CommandId::new("containers.remove");
/// Prune of containers (CONTAINERS-065).
pub(crate) const PRUNE: CommandId = CommandId::new("containers.prune");
/// Remove of an image (CONTAINERS-064).
pub(crate) const REMOVE_IMAGE: CommandId = CommandId::new("containers.remove-image");
/// Prune of images (CONTAINERS-066).
pub(crate) const PRUNE_IMAGES: CommandId = CommandId::new("containers.prune-images");
/// Copy Full Tag (CONTAINERS-068).
pub(crate) const COPY_FULL_TAG: CommandId = CommandId::new("containers.copy-full-tag");
/// The filter that shows all containers (CONTAINERS-050).
pub(crate) const SHOW_ALL_CONTAINERS: CommandId = CommandId::new("containers.show-all-containers");
/// The filter that shows the containers of the solution only, which is out of scope.
pub(crate) const SHOW_ONLY_SOLUTION_CONTAINERS: CommandId = CommandId::new("containers.show-only-solution-containers");
/// Refresh of the Logs tab (CONTAINERS-081).
pub(crate) const REFRESH_LOGS: CommandId = CommandId::new("containers.refresh-logs");
/// Clear of the Logs tab (CONTAINERS-081).
pub(crate) const CLEAR_LOGS: CommandId = CommandId::new("containers.clear-logs");
/// Stream of the Logs tab (CONTAINERS-082).
pub(crate) const TOGGLE_LOG_STREAM: CommandId = CommandId::new("containers.toggle-log-stream");
/// Open Terminal Window, which is out of scope.
pub(crate) const OPEN_TERMINAL: CommandId = CommandId::new("containers.open-terminal");
/// Attach to Process, which is out of scope.
pub(crate) const ATTACH_TO_PROCESS: CommandId = CommandId::new("containers.attach-to-process");
/// Run of an image, which is out of scope.
pub(crate) const RUN_IMAGE: CommandId = CommandId::new("containers.run-image");
/// Run Interactive of an image, which is out of scope.
pub(crate) const RUN_IMAGE_INTERACTIVE: CommandId = CommandId::new("containers.run-image-interactive");
/// Pull of an image, which is out of scope.
pub(crate) const PULL_IMAGE: CommandId = CommandId::new("containers.pull-image");
/// Tag of an image, which is out of scope.
pub(crate) const TAG_IMAGE: CommandId = CommandId::new("containers.tag-image");

/// The argument that names a container.
pub(crate) const CONTAINER_ARGUMENT: &str = "container";
/// The argument that names an image.
pub(crate) const IMAGE_ARGUMENT: &str = "image";
/// The argument that names a group.
pub(crate) const GROUP_ARGUMENT: &str = "group";

/// The container that a command acts on in place of the selected one.
const OPTIONAL_CONTAINER: &[CommandParameter] = &[CommandParameter {
    name: CONTAINER_ARGUMENT,
    description: "The identifier or the name of a container in the list, as the state containers.window gives them. Without it the selected container is meant.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The container that a command selects.
const REQUIRED_CONTAINER: &[CommandParameter] = &[CommandParameter {
    name: CONTAINER_ARGUMENT,
    description: "The identifier or the name of a container in the list, or the rowId of its row, as the state containers.window gives them.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The image that a command acts on in place of the selected one.
const OPTIONAL_IMAGE: &[CommandParameter] = &[CommandParameter {
    name: IMAGE_ARGUMENT,
    description: "The identifier or the whole name of an image in the list, as the state containers.window gives them. Without it the selected image is meant.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The image that a command selects.
const REQUIRED_IMAGE: &[CommandParameter] = &[CommandParameter {
    name: IMAGE_ARGUMENT,
    description: "The identifier or the whole name of an image in the list, or the rowId of its row, as the state containers.window gives them.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The group that a command selects, opens or closes.
const REQUIRED_GROUP: &[CommandParameter] = &[CommandParameter {
    name: GROUP_ARGUMENT,
    description: "The name of a group of the selected list, as its row in the state containers.window says it.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// Returns the command that shows the window.
pub(crate) const fn show_command() -> Command {
    Command::new(SHOW_CONTAINERS_WINDOW, "Containers").with_shortcut("Ctrl+K, Ctrl+O").with_icon("containers")
}

/// Returns every other command of the window, each with what an AI agent needs for it (CONTAINERS-101).
pub(crate) fn window_commands() -> [Command; 34] {
    [
        Command::new(SHOW_CONTAINERS, "Containers"),
        Command::new(SHOW_IMAGES, "Images"),
        Command::new(SHOW_ENVIRONMENT, "Environment"),
        Command::new(SHOW_LABELS, "Labels"),
        Command::new(SHOW_PORTS, "Ports"),
        Command::new(SHOW_VOLUMES, "Volumes"),
        Command::new(SHOW_FILES, "Files"),
        Command::new(SHOW_LOGS, "Logs"),
        Command::new(SHOW_DETAILS, "Details"),
        Command::new(SHOW_LAYERS, "Layers"),
        Command::new(REFRESH, "Refresh").with_icon("refresh"),
        Command::new(SELECT_CONTAINER, "Select Container").with_parameters(REQUIRED_CONTAINER),
        Command::new(SELECT_IMAGE, "Select Image").with_parameters(REQUIRED_IMAGE),
        Command::new(SELECT_GROUP, "Select Group").with_parameters(REQUIRED_GROUP),
        Command::new(TOGGLE_GROUP, "Expand or Collapse Group").with_parameters(REQUIRED_GROUP),
        Command::new(COLLAPSE_ALL, "Collapse All").with_icon("collapse-all"),
        Command::new(START, "Start").with_icon("start").with_parameters(OPTIONAL_CONTAINER).with_agent_access(NEEDS_RUN_CONTAINERS),
        Command::new(STOP, "Stop").with_icon("cancel-build").with_parameters(OPTIONAL_CONTAINER).with_agent_access(NEEDS_RUN_CONTAINERS),
        Command::new(REMOVE, "Remove").with_icon("remove").with_parameters(OPTIONAL_CONTAINER).with_agent_access(NEEDS_REMOVE),
        Command::new(PRUNE, "Prune").with_long_label("Prune Containers").with_icon("prune").with_agent_access(NEEDS_REMOVE),
        Command::new(REMOVE_IMAGE, "Remove")
            .with_long_label("Remove Image")
            .with_icon("remove")
            .with_parameters(OPTIONAL_IMAGE)
            .with_agent_access(NEEDS_REMOVE),
        Command::new(PRUNE_IMAGES, "Prune").with_long_label("Prune Images").with_icon("prune").with_agent_access(NEEDS_REMOVE),
        Command::new(COPY_FULL_TAG, "Copy Full Tag").with_icon("copy").with_parameters(OPTIONAL_IMAGE),
        Command::new(SHOW_ALL_CONTAINERS, "Show All Containers").with_icon("column-filter"),
        Command::new(SHOW_ONLY_SOLUTION_CONTAINERS, "Show Only Solution Containers"),
        Command::new(REFRESH_LOGS, "Refresh").with_long_label("Refresh Logs").with_icon("refresh"),
        Command::new(CLEAR_LOGS, "Clear").with_long_label("Clear Logs").with_icon("clear-output"),
        Command::new(TOGGLE_LOG_STREAM, "Stream"),
        Command::new(OPEN_TERMINAL, "Open Terminal Window").with_icon("terminal").with_agent_access(NEEDS_RUN_PROGRAMS_IN_CONTAINERS),
        Command::new(ATTACH_TO_PROCESS, "Attach to Process").with_icon("attach-to-process").with_agent_access(NEEDS_RUN_PROGRAMS_IN_CONTAINERS),
        Command::new(RUN_IMAGE, "Run").with_long_label("Run Image").with_icon("start").with_agent_access(NEEDS_RUN_CONTAINERS),
        Command::new(RUN_IMAGE_INTERACTIVE, "Run Interactive").with_icon("run-interactive").with_agent_access(NEEDS_RUN_PROGRAMS_IN_CONTAINERS),
        Command::new(PULL_IMAGE, "Pull").with_long_label("Pull Image").with_icon("pull").with_agent_access(NEEDS_RUN_CONTAINERS),
        Command::new(TAG_IMAGE, "Tag").with_long_label("Tag Image").with_icon("tag").with_agent_access(NEEDS_REMOVE),
    ]
}
