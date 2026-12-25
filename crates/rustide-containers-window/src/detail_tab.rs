//! The [`DetailTab`] type.

use rustide_commands::CommandId;

use crate::{
    list_tab::ListTab,
    window_commands::{SHOW_DETAILS, SHOW_ENVIRONMENT, SHOW_FILES, SHOW_LABELS, SHOW_LAYERS, SHOW_LOGS, SHOW_PORTS, SHOW_VOLUMES},
};

/// One of the tabs of the right pane, which shows something of the selected container or image (CONTAINERS-005).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DetailTab {
    /// The variables of a container's configuration (CONTAINERS-040).
    Environment,
    /// The labels of a container or an image (CONTAINERS-041).
    Labels,
    /// The ports of a container (CONTAINERS-042).
    Ports,
    /// The mounts of a container (CONTAINERS-043).
    Volumes,
    /// The files in a container, which Rustide does not show yet (CONTAINERS-085).
    Files,
    /// The log of a container (CONTAINERS-080).
    Logs,
    /// The description of a container or an image as the client printed it (CONTAINERS-044).
    Details,
    /// The steps that made an image (CONTAINERS-045).
    Layers,
}

impl DetailTab {
    /// Returns the tabs of the list `list`, in their order. The first one is selected at first (CONTAINERS-005).
    pub(crate) const fn of(list: ListTab) -> &'static [Self] {
        match list {
            ListTab::Containers => &[Self::Environment, Self::Labels, Self::Ports, Self::Volumes, Self::Files, Self::Logs, Self::Details],
            ListTab::Images => &[Self::Labels, Self::Details, Self::Layers],
        }
    }

    /// Returns the name that the states give the tab.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Environment => "environment",
            Self::Labels => "labels",
            Self::Ports => "ports",
            Self::Volumes => "volumes",
            Self::Files => "files",
            Self::Logs => "logs",
            Self::Details => "details",
            Self::Layers => "layers",
        }
    }

    /// Returns what the tab says.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Environment => "Environment",
            Self::Labels => "Labels",
            Self::Ports => "Ports",
            Self::Volumes => "Volumes",
            Self::Files => "Files",
            Self::Logs => "Logs",
            Self::Details => "Details",
            Self::Layers => "Layers",
        }
    }

    /// Returns the command that selects the tab.
    pub(crate) const fn command(self) -> CommandId {
        match self {
            Self::Environment => SHOW_ENVIRONMENT,
            Self::Labels => SHOW_LABELS,
            Self::Ports => SHOW_PORTS,
            Self::Volumes => SHOW_VOLUMES,
            Self::Files => SHOW_FILES,
            Self::Logs => SHOW_LOGS,
            Self::Details => SHOW_DETAILS,
            Self::Layers => SHOW_LAYERS,
        }
    }

    /// Returns the columns of the tab's table, each with its identifier and its heading, or none for a tab that shows lines of text.
    pub(crate) const fn columns(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Environment | Self::Labels => &[("name", "Name"), ("value", "Value")],
            Self::Ports => &[("containerPort", "Container Port"), ("hostPort", "Host Port"), ("hostIpAddress", "Host IP Address"), ("portType", "Port Type")],
            Self::Volumes => &[("type", "Type"), ("source", "Source"), ("destination", "Destination"), ("permissions", "Permissions"), ("driver", "Driver")],
            Self::Layers => &[("number", "#"), ("createdBy", "Created By"), ("size", "Size")],
            Self::Files | Self::Logs | Self::Details => &[],
        }
    }

    /// Returns what the tab says when it has no rows to show.
    pub(crate) const fn empty_text(self) -> &'static str {
        match self {
            Self::Environment => "No environment variables are set.",
            Self::Labels => "There are no labels.",
            Self::Ports => "This container maps no ports.",
            Self::Volumes => "This container has no volumes.",
            Self::Files => "Start the container to see its files.",
            Self::Logs => "This container has written no log.",
            Self::Details => "The container engine described nothing.",
            Self::Layers => "This image has no layers.",
        }
    }

    /// Returns whether AI agents get what the tab shows only while they may read what is inside containers (CONTAINERS-103).
    pub(crate) const fn holds_contents(self) -> bool {
        match self {
            Self::Environment | Self::Labels | Self::Volumes | Self::Files | Self::Logs | Self::Details | Self::Layers => true,
            Self::Ports => false,
        }
    }

    /// Returns the columns that AI agents keep while they may not read what is inside containers (CONTAINERS-103). A tab that [holds
    /// contents](Self::holds_contents) and keeps none shows them no rows at all.
    pub(crate) const fn columns_without_contents(self) -> &'static [&'static str] {
        match self {
            Self::Environment | Self::Labels => &["name"],
            Self::Ports => &["containerPort", "hostPort", "hostIpAddress", "portType"],
            Self::Volumes => &["type", "permissions", "driver"],
            Self::Layers => &["number", "size"],
            Self::Files | Self::Logs | Self::Details => &[],
        }
    }
}
