//! The [`ContainerEntry`] type.

use serde_json::{Map, Value};

use crate::{
    clean_text::{LINE_LIMIT, clean_line},
    engine_json::text_of,
    engine_names::checked_container_id,
};

/// The label that the Compose tool gives the containers of a project (CONTAINERS-021).
const COMPOSE_PROJECT_LABEL: &str = "com.docker.compose.project";

/// How many characters of an identifier stand for a container or an image without a name.
pub(crate) const SHORT_ID_LENGTH: usize = 12;

/// A container, as the client lists it. Every text is cleaned (CONTAINERS-113).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ContainerEntry {
    /// Its identifier, as it is shown and given to agents.
    pub(crate) id: String,
    /// Its identifier as the client printed it, when that is one that Rustide hands to the client (CONTAINERS-105, CONTAINERS-119).
    pub(crate) passable_id: Option<String>,
    /// Its name, which may be empty.
    pub(crate) name: String,
    /// The image it was made from.
    pub(crate) image: String,
    /// Its state, as the client names it, such as `running` or `exited`.
    pub(crate) state: String,
    /// The Compose project it belongs to, if it belongs to one.
    pub(crate) compose_project: Option<String>,
}

impl ContainerEntry {
    /// Returns the container that `object`, an object of the client's listing, describes, or `None` when it names no identifier (CONTAINERS-112). A field
    /// of another type than expected counts as absent.
    pub(crate) fn from_json(object: &Map<String, Value>) -> Option<Self> {
        let printed_id = text_of(object, &["ID", "Id"])?;
        let id = clean_line(printed_id, LINE_LIMIT);
        if id.is_empty() {
            return None;
        }
        let first_name = match object.get("Names") {
            Some(Value::String(names)) => names.split(',').next().map(str::to_owned),
            Some(Value::Array(names)) => names.first().and_then(Value::as_str).map(str::to_owned),
            Some(Value::Null | Value::Bool(_) | Value::Number(_) | Value::Object(_)) | None => None,
        };
        let name = first_name.map(|name| clean_line(name.trim_start_matches('/'), LINE_LIMIT)).unwrap_or_default();
        Some(Self {
            passable_id: checked_container_id(printed_id).ok().map(str::to_owned),
            id,
            name,
            image: text_of(object, &["Image"]).map(|image| clean_line(image, LINE_LIMIT)).unwrap_or_default(),
            state: text_of(object, &["State"]).map(|state| clean_line(state, LINE_LIMIT)).unwrap_or_default(),
            compose_project: compose_project(object.get("Labels")),
        })
    }

    /// Returns the name that stands for the container: its name, or the first twelve characters of its identifier when it has none.
    pub(crate) fn shown_name(&self) -> &str {
        if self.name.is_empty() { short_id(&self.id) } else { &self.name }
    }

    /// Returns the name of the icon for the container's state (CONTAINERS-023).
    pub(crate) fn icon(&self) -> &'static str {
        match self.state.as_str() {
            "running" | "restarting" | "removing" => "container-running",
            "paused" => "container-paused",
            _ => "container-stopped",
        }
    }

    /// Returns whether Start applies to the container (CONTAINERS-052).
    pub(crate) fn can_start(&self) -> bool {
        matches!(self.state.as_str(), "created" | "exited")
    }

    /// Returns whether Stop applies to the container (CONTAINERS-052).
    pub(crate) fn can_stop(&self) -> bool {
        matches!(self.state.as_str(), "running" | "restarting" | "paused")
    }

    /// Returns whether the container is one that Prune removes (CONTAINERS-065).
    pub(crate) fn is_stopped(&self) -> bool {
        matches!(self.state.as_str(), "created" | "exited" | "dead")
    }
}

/// Returns the first twelve characters of the identifier `id`, or all of it when it is shorter.
pub(crate) fn short_id(id: &str) -> &str {
    id.char_indices().nth(SHORT_ID_LENGTH).map_or(id, |(end, _)| id.get(..end).unwrap_or(id))
}

/// Returns the Compose project that `labels` name, cleaned: the client prints the labels as one text of `name=value` with commas between them, or as an
/// object.
fn compose_project(labels: Option<&Value>) -> Option<String> {
    let project = match labels? {
        Value::String(labels) => {
            labels.split(',').find_map(|label| label.split_once('=').filter(|(name, _)| *name == COMPOSE_PROJECT_LABEL)).map(|(_, value)| value)
        }
        Value::Object(labels) => labels.get(COMPOSE_PROJECT_LABEL).and_then(Value::as_str),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::Array(_) => None,
    }?;
    Some(clean_line(project, LINE_LIMIT)).filter(|project| !project.trim().is_empty())
}

#[cfg(test)]
#[path = "../tests/unit/container_entry.rs"]
mod tests;
