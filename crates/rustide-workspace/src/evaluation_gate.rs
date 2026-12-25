//! The [`EvaluationGate`] type.

use std::{
    collections::HashMap,
    mem,
    path::{Path, PathBuf},
    sync::Arc,
};

use parking_lot::Mutex;
use rustide_platform::PathSet;

use crate::{EvaluationCause, EvaluationRefusal, EvaluationWork, build_file::is_build_file};

/// The one place that decides whether projects may be evaluated, the solution loaded or built, tests run or a program started (MCPOPTIONS-061,
/// MCPOPTIONS-065, MCPOPTIONS-066). Clones share what they know, and it may be asked from any thread; it never looks at the disk.
///
/// All of these run what project files say. An agent that can write files must not get its text run that way, so the gate remembers which files agents have
/// written since a person last let the whole solution be evaluated. What a person starts is always let through.
///
/// Everything that has something evaluated wants an [`EvaluationClearance`], which only [`Self::decide`] makes, so what forgets to ask does not compile.
#[derive(Debug, Clone, Default)]
pub struct EvaluationGate(Arc<Mutex<GateState>>);

/// What an [`EvaluationGate`] knows.
#[derive(Debug, Default)]
struct GateState {
    /// What agents have written since a person last let the whole solution be evaluated.
    written: AgentChange,
    /// What agents are writing right now, by the number of the write: a person's evaluation does not end these.
    writing: HashMap<u64, AgentChange>,
    /// The number of the next write.
    next_write: u64,
    /// For each project of the solution the files that its last evaluation read, or `None` while nobody knows them.
    inputs: HashMap<PathBuf, Option<PathSet>>,
}

/// Which files something that an agent does changes.
#[derive(Debug, Clone, Default)]
pub struct AgentChange {
    /// The files, under every name that is known for them, unless the change counts always.
    files: PathSet,
    /// Whether the change counts for every evaluation: a file is among it that the build takes by its name, or nobody knows beforehand which files change.
    counts_always: bool,
}

/// Something that an agent writes at the moment ([`EvaluationGate::begin_writing`]). Dropping it says that the write has ended.
#[derive(Debug)]
#[must_use = "what the agent writes counts only until this is dropped if a person evaluates the solution meanwhile"]
pub struct AgentWriting {
    /// Where the write is noted.
    gate: EvaluationGate,
    /// The number of the write.
    number: u64,
}

/// The gate's leave to have something evaluated. It is asked for right before the work begins and does not keep: what waits meanwhile, such as in a queue,
/// asks [`Self::still_holds`].
#[derive(Debug, Clone)]
pub struct EvaluationClearance {
    /// The gate that gave it.
    gate: EvaluationGate,
    /// Who causes the work.
    cause: EvaluationCause,
    /// What the work is.
    work: EvaluationWork,
}

impl AgentChange {
    /// Returns the change of the files at `paths`.
    pub fn of_files(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut files = PathSet::default();
        for path in paths {
            if is_build_file(&path) {
                return Self::of_unknown_files();
            }
            files.extend([path]);
        }
        Self { files, counts_always: false }
    }

    /// Returns the change of files that nobody knows beforehand, such as by a checkout.
    pub fn of_unknown_files() -> Self {
        Self { files: PathSet::default(), counts_always: true }
    }

    /// Adds what `other` changes.
    fn extend(&mut self, other: Self) {
        if self.counts_always || other.counts_always {
            *self = Self::of_unknown_files();
        } else {
            self.files.append(other.files);
        }
    }

    /// Returns whether an evaluation that read `inputs` can give something else after the change. When they are not known, every file counts.
    fn matters_for(&self, inputs: Option<&PathSet>) -> bool {
        self.counts_always || inputs.map_or_else(|| !self.files.is_empty(), |known| self.files.intersects(known))
    }
}

impl EvaluationGate {
    /// Decides whether `cause` may have `work` done now.
    ///
    /// # Errors
    ///
    /// Returns what an agent lacks for it, or that Rustide itself has to wait.
    pub fn decide(&self, cause: EvaluationCause, work: EvaluationWork) -> Result<EvaluationClearance, EvaluationRefusal> {
        match cause {
            EvaluationCause::Person => {}
            EvaluationCause::Agent { may_open_solutions, may_run_programs } => {
                if work.runs_programs() && !may_run_programs {
                    return Err(EvaluationRefusal::NeedsRunPrograms);
                }
                let is_load = matches!(work, EvaluationWork::Load);
                if !may_open_solutions && (is_load || self.is_changed_for(&work)) {
                    return Err(EvaluationRefusal::NeedsOpenSolutions);
                }
            }
            EvaluationCause::Rustide => {
                if self.is_changed_for(&work) {
                    return Err(EvaluationRefusal::Waits);
                }
            }
        }
        Ok(EvaluationClearance { gate: self.clone(), cause, work })
    }

    /// Notes that an agent begins to write what `change` names. It counts from now on until a person evaluates the whole solution after the returned value
    /// was dropped.
    pub fn begin_writing(&self, change: AgentChange) -> AgentWriting {
        let mut state = self.0.lock();
        let number = state.next_write;
        state.next_write = number.saturating_add(1);
        state.writing.insert(number, change);
        AgentWriting { gate: self.clone(), number }
    }

    /// Takes in that the solution with the projects at `projects` was opened, whose evaluations are not known yet.
    pub fn set_projects(&self, projects: impl IntoIterator<Item = PathBuf>) {
        self.0.lock().inputs = projects.into_iter().map(|project| (project, None)).collect();
    }

    /// Takes in that the last evaluation of the project at `project` read the files at `inputs`, or that nobody knows what it read.
    pub fn set_inputs(&self, project: &Path, inputs: Option<Vec<PathBuf>>) {
        self.0.lock().inputs.insert(project.to_path_buf(), inputs.map(|paths| paths.into_iter().collect()));
    }

    /// Returns whether the last evaluation of the project at `project` read the file at `path`, or would have if it had been there, or the build takes it by
    /// its name alone. When nobody knows what it read, only the name counts.
    pub fn is_read_by(&self, project: &Path, path: &Path) -> bool {
        is_build_file(path) || self.0.lock().inputs.get(project).and_then(Option::as_ref).is_some_and(|inputs| inputs.contains(path))
    }

    /// Returns whether an agent has written something that makes `work` give or do something else.
    fn is_changed_for(&self, work: &EvaluationWork) -> bool {
        let state = self.0.lock();
        let mut changes = state.writing.values().chain([&state.written]);
        match work {
            EvaluationWork::Project(project) => {
                let inputs = state.inputs.get(project).and_then(Option::as_ref);
                changes.any(|change| change.matters_for(inputs))
            }
            EvaluationWork::Load | EvaluationWork::Build | EvaluationWork::Run => {
                // The files that MSBuild takes by itself count also while no project is known.
                changes.any(|change| change.counts_always || state.inputs.values().any(|inputs| change.matters_for(inputs.as_ref())))
            }
        }
    }
}

impl Drop for AgentWriting {
    fn drop(&mut self) {
        let mut state = self.gate.0.lock();
        let change = state.writing.remove(&self.number).unwrap_or_default();
        let mut written = mem::take(&mut state.written);
        written.extend(change);
        state.written = written;
    }
}

impl EvaluationClearance {
    /// Checks again whether the work may begin: an agent can have written something since the clearance was given.
    ///
    /// # Errors
    ///
    /// Returns what [`EvaluationGate::decide`] says now.
    pub fn still_holds(&self) -> Result<(), EvaluationRefusal> {
        self.gate.decide(self.cause, self.work.clone()).map(drop)
    }

    /// Forgets what agents have written, because the whole solution is evaluated right now for a person, who takes it as it is. What is still being written
    /// goes on counting. This does nothing when somebody else is behind the work or when it is not about the whole solution.
    pub fn accept_changes(&self) {
        let is_whole = matches!(self.work, EvaluationWork::Load | EvaluationWork::Build);
        if self.cause == EvaluationCause::Person && is_whole {
            self.gate.0.lock().written = AgentChange::default();
        }
    }

    /// Returns the clearance for doing the same again without anybody asking for it, such as in a language host that was started again.
    ///
    /// # Errors
    ///
    /// Returns that it has to wait while what an agent has written stands in the way (MCPOPTIONS-065).
    pub(crate) fn for_repeating(&self) -> Result<Self, EvaluationRefusal> {
        self.gate.decide(EvaluationCause::Rustide, self.work.clone())
    }
}

#[cfg(test)]
#[path = "../tests/unit/evaluation_gate.rs"]
mod tests;
