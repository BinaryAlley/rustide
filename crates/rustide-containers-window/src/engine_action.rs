//! The [`EngineAction`] type.

use std::time::Duration;

use rustide_commands::CommandId;

use crate::{
    EngineLimits, engine_commands,
    error::EngineError,
    list_tab::ListTab,
    window_commands::{PRUNE, PRUNE_IMAGES, REMOVE, REMOVE_IMAGE, START, STOP},
};

/// Something that changes the container engine (CONTAINERS-061 to CONTAINERS-066). It names what it acts on as the list said it when the action was asked
/// for, so that a question that is answered later still acts on that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EngineAction {
    /// Starts a container.
    Start {
        /// The container's identifier, when it is one that Rustide hands to the client.
        id: Option<String>,
        /// The name that stands for the container in messages.
        name: String,
    },
    /// Stops a container.
    Stop {
        /// The container's identifier, when it is one that Rustide hands to the client.
        id: Option<String>,
        /// The name that stands for the container in messages.
        name: String,
    },
    /// Removes a container.
    Remove {
        /// The container's identifier, when it is one that Rustide hands to the client.
        id: Option<String>,
        /// The name that stands for the container in messages.
        name: String,
        /// Whether the container ran when the action was asked for, so that the engine has to stop it by force first.
        is_running: bool,
    },
    /// Removes a name of an image, or an image without a name.
    RemoveImage {
        /// The name or the identifier, when it is one that Rustide hands to the client.
        passable_name: Option<String>,
        /// The name that stands for the image in messages.
        name: String,
    },
    /// Removes every stopped container.
    PruneContainers,
    /// Removes every image without a name that no container uses.
    PruneImages,
}

impl EngineAction {
    /// Returns the command that asks for the action, which is how the state names it.
    pub(crate) const fn command(&self) -> CommandId {
        match self {
            Self::Start { .. } => START,
            Self::Stop { .. } => STOP,
            Self::Remove { .. } => REMOVE,
            Self::RemoveImage { .. } => REMOVE_IMAGE,
            Self::PruneContainers => PRUNE,
            Self::PruneImages => PRUNE_IMAGES,
        }
    }

    /// Returns the name of what the action acts on, which is empty for one that acts on all.
    pub(crate) fn target(&self) -> &str {
        match self {
            Self::Start { name, .. } | Self::Stop { name, .. } | Self::Remove { name, .. } | Self::RemoveImage { name, .. } => name,
            Self::PruneContainers | Self::PruneImages => "",
        }
    }

    /// Returns the list that the action changes, which is read again when it has ended (CONTAINERS-012).
    pub(crate) const fn list(&self) -> ListTab {
        match self {
            Self::Start { .. } | Self::Stop { .. } | Self::Remove { .. } | Self::PruneContainers => ListTab::Containers,
            Self::RemoveImage { .. } | Self::PruneImages => ListTab::Images,
        }
    }

    /// Returns the arguments that the client gets for the action.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::RefusedName`] when the action names something in a way that Rustide does not hand to the client (CONTAINERS-105).
    pub(crate) fn arguments(&self) -> Result<Vec<String>, EngineError> {
        let passable = |name: &Option<String>| name.clone().ok_or(EngineError::RefusedName);
        match self {
            Self::Start { id, .. } => engine_commands::start_container(&passable(id)?),
            Self::Stop { id, .. } => engine_commands::stop_container(&passable(id)?),
            Self::Remove { id, is_running, .. } => engine_commands::remove_container(&passable(id)?, *is_running),
            Self::RemoveImage { passable_name, .. } => engine_commands::remove_image(&passable(passable_name)?),
            Self::PruneContainers => Ok(engine_commands::prune_containers()),
            Self::PruneImages => Ok(engine_commands::prune_images()),
        }
    }

    /// Returns how long the client may take for the action, of `limits` (CONTAINERS-110).
    pub(crate) const fn time_limit(&self, limits: &EngineLimits) -> Duration {
        match self {
            Self::Start { .. } | Self::Stop { .. } | Self::Remove { .. } | Self::RemoveImage { .. } => limits.action_time,
            Self::PruneContainers | Self::PruneImages => limits.prune_time,
        }
    }

    /// Returns what the status bar says while the action runs (CONTAINERS-070).
    pub(crate) fn running_text(&self) -> String {
        match self {
            Self::Start { name, .. } => format!("Starting {name}..."),
            Self::Stop { name, .. } => format!("Stopping {name}..."),
            Self::Remove { name, .. } | Self::RemoveImage { name, .. } => format!("Removing {name}..."),
            Self::PruneContainers => "Removing the stopped containers...".to_owned(),
            Self::PruneImages => "Removing the unused images...".to_owned(),
        }
    }

    /// Returns what the status bar says when the action has gone well (CONTAINERS-070).
    pub(crate) fn done_text(&self) -> String {
        match self {
            Self::Start { name, .. } => format!("Started {name}."),
            Self::Stop { name, .. } => format!("Stopped {name}."),
            Self::Remove { name, .. } | Self::RemoveImage { name, .. } => format!("Removed {name}."),
            Self::PruneContainers => "Removed the stopped containers.".to_owned(),
            Self::PruneImages => "Removed the unused images.".to_owned(),
        }
    }

    /// Returns what the status bar says when the action has failed (CONTAINERS-071).
    pub(crate) fn failed_text(&self) -> String {
        match self {
            Self::Start { name, .. } => format!("Could not start {name}."),
            Self::Stop { name, .. } => format!("Could not stop {name}."),
            Self::Remove { name, .. } | Self::RemoveImage { name, .. } => format!("Could not remove {name}."),
            Self::PruneContainers => "Could not remove the stopped containers.".to_owned(),
            Self::PruneImages => "Could not remove the unused images.".to_owned(),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/engine_action.rs"]
mod tests;
