//! The [`CreationLog`], [`BegunCreation`] and [`CreationEnd`] types.

use std::{collections::VecDeque, path::PathBuf};

use rustide_host_protocol::LeftOutStep;
use rustide_user_interface::{FileAccess, OUTSIDE_PROJECT, StatePart, TextByReader, with_restore_refusal};
use serde_json::{Value, json};

use crate::{
    addition_log::{AdditionResult, UNNAMED_REFUSAL},
    error::CreationProblem,
    followed_creation::KeptFiles,
    stop_signal::StopSignal,
    wanted_creation::{SolutionPlace, WantedCreation},
};

/// How many creations are remembered (NEWPROJ-093).
const REMEMBERED_COUNT: usize = 20;

/// The creations of projects that ran last and the one that runs: one at a time (NEWPROJ-090, NEWPROJ-093).
#[derive(Debug, Default)]
pub(crate) struct CreationLog {
    /// The creations, oldest first. Only the last one can be running.
    creations: VecDeque<BegunCreation>,
    /// The number of the last creation.
    last_number: u64,
}

/// A creation, as its state tells it.
#[derive(Debug)]
pub(crate) struct BegunCreation {
    /// Its number.
    number: u64,
    /// What is created.
    wanted: WantedCreation,
    /// The language, once it is known.
    language: Option<String>,
    /// The solution file, once it is known.
    solution: Option<PathBuf>,
    /// Whether a person began it, so that the kind can be one that the user has installed.
    is_a_persons: bool,
    /// Ends it.
    stop: StopSignal,
    /// How it ended, or that it runs.
    result: AdditionResult,
    /// What the status bar said about it last.
    message: TextByReader,
    /// The steps that nobody did.
    left_out_steps: Vec<LeftOutStep>,
    /// The files that stayed.
    kept: KeptFiles,
    /// Why the packages were not restored after it, if they should have been (NEWPROJ-062).
    restore_refusal: Option<String>,
}

/// How a creation ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CreationEnd {
    /// The project is in its solution.
    Succeeded {
        /// What there is to say about it.
        message: TextByReader,
        /// The steps that nobody did.
        left_out_steps: Vec<LeftOutStep>,
    },
    /// It did not get that far.
    Broken {
        /// Why.
        problem: CreationProblem,
        /// What could not be taken away again.
        kept: KeptFiles,
    },
}

impl CreationEnd {
    /// Returns the word for it.
    pub(crate) const fn result(&self) -> AdditionResult {
        match self {
            Self::Succeeded { .. } => AdditionResult::Succeeded,
            Self::Broken { problem: CreationProblem::Cancelled, .. } => AdditionResult::Cancelled,
            Self::Broken { problem: CreationProblem::Failed(_), .. } => AdditionResult::Failed,
        }
    }
}

impl CreationLog {
    /// Records that `wanted` begins to be created, by a person if it `is_a_persons`, which `stop` ends. Returns the number of the creation.
    pub(crate) fn start(&mut self, wanted: WantedCreation, is_a_persons: bool, stop: StopSignal) -> u64 {
        self.last_number = self.last_number.saturating_add(1);
        let solution = match &wanted.solution {
            SolutionPlace::New { .. } => None,
            SolutionPlace::Open { file, .. } => Some(file.clone()),
        };
        self.creations.push_back(BegunCreation {
            number: self.last_number,
            language: wanted.language.clone(),
            message: message_about(&wanted, AdditionResult::Running, TextByReader::new(format!("Creating {}...", wanted.name))),
            wanted,
            solution,
            is_a_persons,
            stop,
            result: AdditionResult::Running,
            left_out_steps: Vec::new(),
            kept: KeptFiles::default(),
            restore_refusal: None,
        });
        if self.creations.len() > REMEMBERED_COUNT {
            self.creations.pop_front();
        }
        self.last_number
    }

    /// Records the language of the running creation.
    pub(crate) fn set_language(&mut self, language: Option<String>) {
        if let Some(creation) = self.creations.back_mut() {
            creation.language = language;
        }
    }

    /// Records the solution file of the running creation.
    pub(crate) fn set_solution(&mut self, solution: PathBuf) {
        if let Some(creation) = self.creations.back_mut() {
            creation.solution = Some(solution);
        }
    }

    /// Records how the running creation ended.
    pub(crate) fn finish(&mut self, end: CreationEnd) {
        let Some(creation) = self.creations.back_mut() else { return };
        creation.result = end.result();
        let message = match end {
            CreationEnd::Succeeded { message, left_out_steps } => {
                creation.left_out_steps = left_out_steps;
                message
            }
            CreationEnd::Broken { problem, kept } => {
                let message = match problem {
                    CreationProblem::Cancelled => TextByReader::new(format!("{} was not created.", creation.wanted.name)),
                    CreationProblem::Failed(message) => message,
                };
                let sentence = kept.sentence();
                creation.kept = kept;
                if let Some(more) = sentence { message.followed_by(&more) } else { message }
            }
        };
        creation.message = message_about(&creation.wanted, creation.result, message);
    }

    /// Records that the last creation has succeeded, but the packages were not restored after it because of `refusal` (NEWPROJ-062).
    pub(crate) fn set_restore_refusal(&mut self, refusal: String) {
        if let Some(creation) = self.creations.back_mut() {
            creation.restore_refusal = Some(refusal);
        }
    }

    /// Records that there is `message` to say about the creation with the number `number`, which has ended (NEWPROJ-101). Returns whether it is still the last
    /// one.
    pub(crate) fn set_message(&mut self, number: u64, message: TextByReader) -> bool {
        if let Some(creation) = self.creations.iter_mut().find(|creation| creation.number == number) {
            creation.message = message_about(&creation.wanted, creation.result, message);
        }
        self.last_number == number
    }

    /// Returns what the status bar says about the last creation.
    pub(crate) fn message(&self) -> Option<TextByReader> {
        self.creations.back().map(|creation| creation.message.clone())
    }

    /// Returns how the creation with the number `number` ended and what there is to say about it, or `None` while it runs.
    pub(crate) fn ending(&self, number: u64) -> Option<(AdditionResult, &TextByReader)> {
        let creation = self.creations.iter().find(|creation| creation.number == number)?;
        (creation.result != AdditionResult::Running).then_some((creation.result, &creation.message))
    }

    /// Returns what ends the creation that goes on, if one does.
    pub(crate) fn running(&self) -> Option<&StopSignal> {
        self.creations.back().filter(|creation| creation.result == AdditionResult::Running).map(|creation| &creation.stop)
    }

    /// Returns the part `part` of the creations as state for whoever has `access`.
    pub(crate) fn state_for(&self, access: &FileAccess, part: StatePart) -> Value {
        json!({
            "creationCount": self.creations.len(),
            "firstCreation": part.start(),
            "creations": part.read_items(self.creations.iter().skip(part.start()).map(|creation| creation.state_for(access))),
        })
    }
}

impl BegunCreation {
    /// Returns the creation as state for whoever has `access` (NEWPROJ-099).
    fn state_for(&self, access: &FileAccess) -> Value {
        let (number, result, message) = (self.number, self.result.word(), self.message.for_reader(access));
        if self.wanted.check_names(access).is_err() {
            let unnamed = json!({
                "number": number, "kind": null, "language": null, "name": OUTSIDE_PROJECT, "projectFolder": null, "solution": null, "result": result,
                "message": message, "leftOutSteps": [], "keptFiles": [], "keptFileCount": 0,
            });
            return with_restore_refusal(unnamed, self.restore_refusal.as_ref().map(|_| UNNAMED_REFUSAL));
        }
        let is_only_told_of = self.is_a_persons && !access.is_unrestricted();
        let steps: &[LeftOutStep] = if is_only_told_of { &[] } else { &self.left_out_steps };
        // The reason after a person's creation can name any document that is open, as the message can.
        let refusal = self.restore_refusal.as_deref().map(|reason| if is_only_told_of { UNNAMED_REFUSAL } else { reason });
        let state = json!({
            "number": number,
            "kind": (!is_only_told_of).then_some(&self.wanted.kind),
            "language": self.language,
            "name": self.wanted.name,
            "projectFolder": self.wanted.project_folder.to_string_lossy(),
            "solution": self.solution.as_ref().map(|path| path.to_string_lossy()),
            "result": result,
            "message": message,
            "leftOutSteps": steps,
            "keptFiles": self.kept.paths.iter().map(|path| path.to_string_lossy()).collect::<Vec<_>>(),
            "keptFileCount": self.kept.count,
        });
        with_restore_refusal(state, refusal)
    }
}

/// Returns `message` about the creation of `wanted` with `result`, in whose place an agent that may not use the project's place reads one that names nothing.
fn message_about(wanted: &WantedCreation, result: AdditionResult, message: TextByReader) -> TextByReader {
    let unnamed = match result {
        AdditionResult::Running => "A project outside the folders AI agents may use is being created...",
        AdditionResult::Succeeded => "A project outside the folders AI agents may use was created.",
        AdditionResult::Cancelled => "The project was not created.",
        AdditionResult::Failed => "The project could not be created.",
    };
    message.first_without(wanted.places(), unnamed)
}

#[cfg(test)]
#[path = "../tests/unit/creation_log.rs"]
mod tests;
