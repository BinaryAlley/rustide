//! The [`FailedProject`] type.

use std::path::PathBuf;

use gpui::App;
use rustide_commands::ReadingNeeds;
use rustide_user_interface::FileAccess;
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

    /// Returns what an agent needs to read words about the project: none may when it is in a folder that is closed to agents (RESTORE-052).
    pub(crate) fn reading_needs(&self, app: &App) -> ReadingNeeds {
        FileAccess::needs_of(app, &self.path, None)
    }

    /// Returns the project as the state `packages.restore` lists it for whoever reads it now. Like the Error List it names the file to everybody, and has
    /// `withheld` in the place of the reasons for an agent that may not read them (MCPOPTIONS-054).
    pub(crate) fn to_json(&self, app: &App) -> Value {
        match FileAccess::now(app).check_listed_text(app, &self.path) {
            Ok(()) => json!({ "name": self.name(), "path": self.path, "reasons": self.reasons }),
            Err(withheld) => json!({ "name": self.name(), "path": self.path, "reasons": [], "withheld": withheld }),
        }
    }
}
