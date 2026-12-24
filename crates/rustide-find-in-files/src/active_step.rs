//! The [`ActiveStep`] type.

use std::path::PathBuf;

use gpui::{App, Task};
use rustide_commands::ReadingNeeds;
use rustide_user_interface::AgentPermissions;
use rustide_workspace::SourcePosition;
use serde_json::{Value, json};

use crate::find_step::FindStep;

/// The last find step, running or ended.
#[derive(Debug)]
pub(crate) struct ActiveStep {
    /// The number of the operation.
    pub(crate) operation: u64,
    /// What an agent needs to read how it went, which tells something of what it looked for (DEBUGRUN-082).
    pub(crate) needs: ReadingNeeds,
    /// How far it is.
    pub(crate) status: StepStatus,
}

/// How far a find step is.
#[derive(Debug)]
pub(crate) enum StepStatus {
    /// It looks for the match.
    Running {
        /// The step itself, which ends when this is dropped, or `None` while it is found out whether the selected match is replaced before.
        step: Option<FindStep>,
        /// Goes to the match once it is found.
        _going: Task<()>,
    },
    /// It went to a match.
    Found {
        /// The file.
        path: PathBuf,
        /// Where the match begins.
        position: SourcePosition,
        /// Whether the search began again to get there.
        has_begun_again: bool,
    },
    /// There is no match.
    NotFound,
    /// There is no other match: the round that it belongs to has visited them all.
    RoundEnded,
    /// It was ended before it found one.
    Stopped,
}

impl ActiveStep {
    /// Returns whether the step runs.
    pub(crate) const fn is_running(&self) -> bool {
        matches!(self.status, StepStatus::Running { .. })
    }

    /// Returns the step itself while it runs.
    pub(crate) const fn running(&self) -> Option<&FindStep> {
        match &self.status {
            StepStatus::Running { step, .. } => step.as_ref(),
            StepStatus::Found { .. } | StepStatus::NotFound | StepStatus::RoundEnded | StepStatus::Stopped => None,
        }
    }

    /// Returns the step as automation shows it (FINDFILES-062) to whoever reads it now.
    pub(crate) fn to_json(&self, app: &App) -> Value {
        if let Err(withheld) = AgentPermissions::check_needs(app, &self.needs) {
            return json!({ "operation": self.operation, "withheld": withheld });
        }
        let (status, found) = match &self.status {
            StepStatus::Running { .. } => ("running", None),
            StepStatus::Found { path, position, has_begun_again } => ("found", Some((path, position, *has_begun_again))),
            StepStatus::NotFound => ("notFound", None),
            StepStatus::RoundEnded => ("roundEnded", None),
            StepStatus::Stopped => ("stopped", None),
        };
        json!({
            "operation": self.operation,
            "status": status,
            "path": found.map(|(path, _, _)| path.display().to_string()),
            "line": found.map(|(_, position, _)| position.line),
            "column": found.and_then(|(_, position, _)| position.column),
            "hasBegunAgain": found.is_some_and(|(_, _, has_begun_again)| has_begun_again),
        })
    }
}
