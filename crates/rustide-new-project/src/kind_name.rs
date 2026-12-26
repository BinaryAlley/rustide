//! The [`KindName`] type.

use rustide_host_protocol::OfferedProjectKind;
use serde::{Deserialize, Serialize};

use crate::kind_listings::is_same_word;

/// What tells a kind of project apart from the others, also in another list and at another time: its group and its language (NEWPROJ-117).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct KindName {
    /// The short name.
    pub kind: String,
    /// The language, or `None` when the kind is for none.
    pub language: Option<String>,
    /// What the .NET SDK names it by together with the language (NEWPROJ-082), or `None` where only the short name is known.
    pub group: Option<String>,
}

impl KindName {
    /// Returns the name of `kind`.
    pub(crate) fn of(kind: &OfferedProjectKind) -> Self {
        Self { kind: kind.short_names.first().cloned().unwrap_or_default(), language: kind.language.clone(), group: Some(kind.group.clone()) }
    }

    /// Returns whether both name the same kind. The short name counts only where one of them has no group.
    pub(crate) fn is_same_kind(&self, other: &Self) -> bool {
        let is_same_name = match (&self.group, &other.group) {
            (Some(own), Some(others)) => is_same_word(own, others),
            (None, _) | (_, None) => self.kind == other.kind,
        };
        is_same_name && self.language == other.language
    }
}
