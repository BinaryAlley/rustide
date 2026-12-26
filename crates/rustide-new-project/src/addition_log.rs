//! The [`AdditionLog`] type.

use std::{collections::VecDeque, path::PathBuf};

use rustide_user_interface::{FileAccess, OUTSIDE_PROJECT, with_restore_refusal};
use serde_json::{Value, json};

use crate::error::AdditionProblem;

/// How many additions are remembered.
const REMEMBERED_COUNT: usize = 20;

/// What an agent is told in the place of the reason why nothing was restored, when it may not use the project (NEWPROJ-073) or a person has created it
/// (NEWPROJ-062).
pub(crate) const UNNAMED_REFUSAL: &str = "The packages were not restored.";

/// The additions of projects that ran last and the one that runs: one at a time (NEWPROJ-066, NEWPROJ-068).
#[derive(Debug, Default)]
pub(crate) struct AdditionLog {
    /// The additions, oldest first. Only the last one can be running.
    additions: VecDeque<Addition>,
    /// The number of the last addition.
    last_number: u64,
}

/// An addition, as its state tells it.
#[derive(Debug)]
struct Addition {
    /// Its number.
    number: u64,
    /// The file of the project.
    project: PathBuf,
    /// The solution file that it is added to, once that is known.
    solution: Option<PathBuf>,
    /// How it ended, or that it runs.
    result: AdditionResult,
    /// What the status bar said about it last.
    message: String,
    /// Why the packages were not restored after it, if they should have been (NEWPROJ-062).
    restore_refusal: Option<String>,
}

/// How an addition ended, or that it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AdditionResult {
    /// It runs.
    Running,
    /// The project is in the solution.
    Succeeded,
    /// Somebody gave it up.
    Cancelled,
    /// The project could not be added.
    Failed,
}

impl AdditionResult {
    /// Returns how an addition with `outcome` ended.
    pub(crate) const fn of(outcome: &Result<String, AdditionProblem>) -> Self {
        match outcome {
            Ok(_) => Self::Succeeded,
            Err(AdditionProblem::Cancelled(_)) => Self::Cancelled,
            Err(AdditionProblem::Refused(_) | AdditionProblem::Failed(_)) => Self::Failed,
        }
    }

    /// Returns what an agent is told of an addition with this result in the place of the message, when it may not use the project (NEWPROJ-073).
    pub(crate) const fn unnamed_message(self) -> &'static str {
        match self {
            Self::Running => "A project outside the folders AI agents may use is being added to the solution...",
            Self::Succeeded => "A project outside the folders AI agents may use was added to the solution.",
            Self::Cancelled => "The project was not added.",
            Self::Failed => "The project could not be added.",
        }
    }

    /// Returns the word for it in the state.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }
}

impl AdditionLog {
    /// Records that the project at `project` begins to be added, about which the status bar says `message`, and returns the number of the addition.
    pub(crate) fn start(&mut self, project: PathBuf, message: String) -> u64 {
        self.last_number = self.last_number.saturating_add(1);
        self.additions.push_back(Addition {
            number: self.last_number,
            project,
            solution: None,
            result: AdditionResult::Running,
            message,
            restore_refusal: None,
        });
        if self.additions.len() > REMEMBERED_COUNT {
            self.additions.pop_front();
        }
        self.last_number
    }

    /// Says that the running addition is one to the solution file `solution`, which its message can name.
    pub(crate) fn set_solution(&mut self, solution: PathBuf) {
        if let Some(addition) = self.additions.back_mut() {
            addition.solution = Some(solution);
        }
    }

    /// Records how the running addition ended: with what the status bar says after a success, or with what went wrong.
    pub(crate) fn finish(&mut self, outcome: &Result<String, AdditionProblem>) {
        let Some(addition) = self.additions.back_mut() else { return };
        addition.result = AdditionResult::of(outcome);
        addition.message = outcome.as_ref().map_or_else(ToString::to_string, Clone::clone);
    }

    /// Records that the last addition has succeeded, but the packages were not restored after it because of `refusal` (NEWPROJ-062).
    pub(crate) fn set_restore_refusal(&mut self, refusal: String) {
        if let Some(addition) = self.additions.back_mut() {
            addition.restore_refusal = Some(refusal);
        }
    }

    /// Returns whether a project is being added now.
    pub(crate) fn is_running(&self) -> bool {
        self.additions.back().is_some_and(|addition| addition.result == AdditionResult::Running)
    }

    /// Returns the additions as state.
    pub(crate) fn to_json(&self) -> Value {
        let additions: Vec<Value> = self.additions.iter().map(Addition::to_json).collect();
        json!({ "additions": additions })
    }

    /// Returns the additions as state for whoever has `access`. One whose project or solution they may not use is told without a name (NEWPROJ-073).
    pub(crate) fn to_json_for(&self, access: &FileAccess) -> Value {
        if access.is_unrestricted() {
            return self.to_json();
        }
        let additions: Vec<Value> = self.additions.iter().map(|addition| addition.to_json_for(access)).collect();
        json!({ "additions": additions })
    }
}

impl Addition {
    /// Returns the addition as state.
    fn to_json(&self) -> Value {
        let state = json!({ "number": self.number, "project": self.project.to_string_lossy(), "result": self.result.word(), "message": self.message });
        with_restore_refusal(state, self.restore_refusal.as_deref())
    }

    /// Returns the addition as state for whoever has `access`.
    fn to_json_for(&self, access: &FileAccess) -> Value {
        if [&self.project].into_iter().chain(&self.solution).all(|file| access.check(file, None).is_ok()) {
            return self.to_json();
        }
        let state = json!({ "number": self.number, "project": OUTSIDE_PROJECT, "result": self.result.word(), "message": self.result.unnamed_message() });
        with_restore_refusal(state, self.restore_refusal.as_ref().map(|_| UNNAMED_REFUSAL))
    }
}

#[cfg(test)]
#[path = "../tests/unit/addition_log.rs"]
mod tests;
