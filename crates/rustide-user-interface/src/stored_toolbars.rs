//! The [`StoredToolbars`] type.

use std::collections::BTreeSet;

use serde::Deserialize as _;
use serde_json::Value;

/// Which toolbars are hidden, as the file of the window layout has them (ADR 0008).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct StoredToolbars {
    /// The commands of the hidden toolbars, also of those that nobody registers.
    pub(crate) hidden: BTreeSet<String>,
}

impl StoredToolbars {
    /// Returns what `section` of the file says.
    ///
    /// # Errors
    ///
    /// Returns what makes it impossible (DOCK-052).
    pub(crate) fn read(section: &Value) -> Result<Self, String> {
        Self::deserialize(section).map_err(|error| error.to_string())
    }
}

#[cfg(test)]
#[path = "../tests/unit/stored_toolbars.rs"]
mod tests;
