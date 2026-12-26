//! The [`KindName`] type.

use rustide_host_protocol::OfferedProjectKind;
use serde::{Deserialize, Serialize};

/// What tells a kind of project apart from the others, also in another list and at another time: its main short name and its language (NEWPROJ-058).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct KindName {
    /// The short name.
    pub kind: String,
    /// The language, or `None` when the kind is for none.
    pub language: Option<String>,
}

impl KindName {
    /// Returns the name of `kind`.
    pub(crate) fn of(kind: &OfferedProjectKind) -> Self {
        Self { kind: kind.short_names.first().cloned().unwrap_or_default(), language: kind.language.clone() }
    }
}
