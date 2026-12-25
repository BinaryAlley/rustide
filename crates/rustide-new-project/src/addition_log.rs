//! The [`AdditionLog`] type.

use std::{collections::VecDeque, path::PathBuf};

use serde_json::{Value, json};

use crate::error::AdditionProblem;

/// How many additions are remembered.
const REMEMBERED_COUNT: usize = 20;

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
    /// How it ended, or that it runs.
    result: AdditionResult,
    /// What the status bar said about it last.
    message: String,
}

/// How an addition ended, or that it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AdditionResult {
    /// It runs.
    Running,
    /// The project is in the solution.
    Succeeded,
    /// Somebody gave it up.
    Cancelled,
    /// The project could not be added.
    Failed,
}

impl AdditionLog {
    /// Records that the project at `project` begins to be added, about which the status bar says `message`, and returns the number of the addition.
    pub(crate) fn start(&mut self, project: PathBuf, message: String) -> u64 {
        self.last_number = self.last_number.saturating_add(1);
        self.additions.push_back(Addition { number: self.last_number, project, result: AdditionResult::Running, message });
        if self.additions.len() > REMEMBERED_COUNT {
            self.additions.pop_front();
        }
        self.last_number
    }

    /// Records how the running addition ended: with what the status bar says after a success, or with what went wrong.
    pub(crate) fn finish(&mut self, outcome: &Result<String, AdditionProblem>) {
        let Some(addition) = self.additions.back_mut() else { return };
        (addition.result, addition.message) = match outcome {
            Ok(message) => (AdditionResult::Succeeded, message.clone()),
            Err(problem @ AdditionProblem::Cancelled(_)) => (AdditionResult::Cancelled, problem.to_string()),
            Err(problem @ (AdditionProblem::Refused(_) | AdditionProblem::Failed(_))) => (AdditionResult::Failed, problem.to_string()),
        };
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
}

impl Addition {
    /// Returns the addition as state.
    fn to_json(&self) -> Value {
        let result = match self.result {
            AdditionResult::Running => "running",
            AdditionResult::Succeeded => "succeeded",
            AdditionResult::Cancelled => "cancelled",
            AdditionResult::Failed => "failed",
        };
        json!({ "number": self.number, "project": self.project.to_string_lossy(), "result": result, "message": self.message })
    }
}

#[cfg(test)]
#[path = "../tests/unit/addition_log.rs"]
mod tests;
