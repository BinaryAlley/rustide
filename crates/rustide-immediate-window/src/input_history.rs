//! The [`InputHistory`] type.

use std::{collections::VecDeque, mem};

/// How many inputs are kept.
const MAXIMUM_INPUTS: usize = 1_000;

/// What a person has run in the sheet, for Up and Down (IMMEDIATE-006). No agent is told of it (IMMEDIATE-027).
#[derive(Debug, Default)]
pub(crate) struct InputHistory {
    /// The inputs, the oldest first.
    inputs: VecDeque<String>,
    /// Which of them is in the last line, or `None` while that has what is being typed.
    position: Option<usize>,
    /// What was being typed before the first Up.
    draft: String,
}

impl InputHistory {
    /// Adds `input`, unless it is the newest one already, and goes back to the end.
    pub(crate) fn record(&mut self, input: &str) {
        self.leave();
        if self.inputs.back().is_some_and(|newest| newest == input) {
            return;
        }
        if self.inputs.len() >= MAXIMUM_INPUTS {
            self.inputs.pop_front();
        }
        self.inputs.push_back(input.to_owned());
    }

    /// Goes back to the end: the next Up brings the newest input.
    pub(crate) fn leave(&mut self) {
        self.position = None;
        self.draft.clear();
    }

    /// Goes to the input before and returns it, or `None` when there is none. `typed` is what is in the last line, which comes back at the end.
    pub(crate) fn previous(&mut self, typed: &str) -> Option<String> {
        let position = match self.position {
            Some(position) => position.checked_sub(1)?,
            None => self.inputs.len().checked_sub(1)?,
        };
        if self.position.is_none() {
            typed.clone_into(&mut self.draft);
        }
        self.position = Some(position);
        self.inputs.get(position).cloned()
    }

    /// Goes to the input after and returns it, or behind the newest one what was being typed. Returns `None` when that is in the last line already.
    pub(crate) fn next(&mut self) -> Option<String> {
        let position = self.position?.saturating_add(1);
        if let Some(input) = self.inputs.get(position) {
            self.position = Some(position);
            return Some(input.clone());
        }
        self.position = None;
        Some(mem::take(&mut self.draft))
    }
}

#[cfg(test)]
#[path = "../tests/unit/input_history.rs"]
mod tests;
