//! The [`FailedProject`] type.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::project_record::project_name;

/// A project whose packages could not be restored (RESTORE-014, RESTORE-040).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FailedProject {
    /// The project's file.
    pub(crate) path: PathBuf,
    /// Why, in the words of NuGet, each once.
    pub(crate) reasons: Vec<String>,
}

impl FailedProject {
    /// Returns the name of the project.
    pub(crate) fn name(&self) -> String {
        project_name(&self.path.to_string_lossy())
    }

    /// Returns the project as the state `packages.restore` lists it.
    pub(crate) fn to_json(&self) -> Value {
        json!({ "name": self.name(), "path": self.path, "reasons": self.reasons })
    }
}
