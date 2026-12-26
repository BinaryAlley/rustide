//! The [`KindName`] type.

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
