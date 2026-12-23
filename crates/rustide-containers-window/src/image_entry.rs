//! The [`ImageEntry`] type.

use serde_json::{Map, Value};

use crate::{
    clean_text::{LINE_LIMIT, clean_line},
    container_entry::short_id,
    engine_json::text_of,
    engine_names::checked_image_name,
    listing::ListedEntry,
};

/// What the client prints as the name and as the tag of an image that has none.
const NO_NAME: &str = "<none>";

/// The registry of an image whose name has no host (CONTAINERS-031).
pub(crate) const DEFAULT_REGISTRY: &str = "docker.io";

/// What an identifier of an image begins with, before its digits.
const DIGEST_PREFIX: &str = "sha256:";

/// One name of an image, or an image without a name, as the client lists it. Every text is cleaned (CONTAINERS-113).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ImageEntry {
    /// The image's identifier, as it is shown and given to agents.
    pub(crate) id: String,
    /// The whole name: the host if it has one, the name, a colon and the tag. `None` for an image without a name or without a tag (CONTAINERS-033).
    pub(crate) reference: Option<String>,
    /// What Rustide hands to the client to name this entry: the whole name as the client printed it, or the identifier for an image without a name. `None`
    /// when that is nothing Rustide hands on (CONTAINERS-105, CONTAINERS-119).
    pub(crate) passable_name: Option<String>,
}

impl ImageEntry {
    /// Returns the image that `object`, an object of the client's listing, describes, or `None` when it names no identifier (CONTAINERS-112). A field of
    /// another type than expected counts as absent.
    pub(crate) fn from_json(object: &Map<String, Value>) -> Option<Self> {
        let printed_id = text_of(object, &["ID", "Id"])?;
        let id = clean_line(printed_id, LINE_LIMIT);
        if id.is_empty() {
            return None;
        }
        let part = |name: &str| text_of(object, &[name]).filter(|text| !text.is_empty() && *text != NO_NAME);
        let printed_reference = part("Repository").zip(part("Tag")).map(|(repository, tag)| format!("{repository}:{tag}"));
        let passable_name = checked_image_name(printed_reference.as_deref().unwrap_or(printed_id)).ok().map(str::to_owned);
        let reference = printed_reference.map(|printed| clean_line(&printed, LINE_LIMIT));
        Some(Self { id, reference, passable_name })
    }

    /// Returns the host of the image's registry, [`DEFAULT_REGISTRY`] for a name without one, or `None` for an image without a name.
    pub(crate) fn registry(&self) -> Option<&str> {
        let reference = self.reference.as_deref()?;
        Some(split_registry(reference).map_or(DEFAULT_REGISTRY, |(registry, _)| registry))
    }

    /// Returns what the image's row shows: its name without the host, with its tag, or the first twelve characters of its identifier (CONTAINERS-032,
    /// CONTAINERS-033).
    pub(crate) fn shown_name(&self) -> String {
        match self.reference.as_deref() {
            Some(reference) => split_registry(reference).map_or(reference, |(_, name)| name).to_owned(),
            None => short_id(self.id.strip_prefix(DIGEST_PREFIX).unwrap_or(&self.id)).to_owned(),
        }
    }

    /// Returns what Copy Full Tag copies: the whole name, or the identifier of an image without a name (CONTAINERS-068).
    pub(crate) fn full_tag(&self) -> &str {
        self.reference.as_deref().unwrap_or(&self.id)
    }
}

impl ListedEntry for ImageEntry {
    fn id(&self) -> &str {
        &self.id
    }
}

/// Returns the host and the rest of the image name `reference`, or `None` when it names no host: the part before the first slash is a host when it has a dot
/// or a colon in it or is `localhost` (CONTAINERS-031).
fn split_registry(reference: &str) -> Option<(&str, &str)> {
    reference.split_once('/').filter(|(first, _)| first.contains(['.', ':']) || *first == "localhost")
}

#[cfg(test)]
#[path = "../tests/unit/image_entry.rs"]
mod tests;
