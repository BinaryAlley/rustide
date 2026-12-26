//! The [`EvaluationGate`] type.

use std::{
    collections::HashMap,
    mem,
    path::{Path, PathBuf},
    sync::Arc,
};

use parking_lot::Mutex;
use rustide_platform::PathSet;

use crate::{
    AgentNoteError, EvaluationCause, EvaluationRefusal, EvaluationWork,
    agent_notes::{AgentNote, AgentNotes, NoteKind, NotedPlace, follow},
    build_file::is_build_file,
};

/// The one place that decides whether projects may be evaluated, the solution loaded or built, tests run or a program started (MCPOPTIONS-061,
/// MCPOPTIONS-065, MCPOPTIONS-066). Clones share what they know, and it may be asked from any thread. Deciding never looks at the disk.
///
/// All of these run what project files say. An agent that can write files must not get its text run that way, so the gate remembers which files agents have
/// written since a person last let the whole solution be evaluated. What a person starts is always let through.
///
/// So that this outlives the session, it is also noted in Rustide's private folder, once [`Self::keep_notes`] was told where that is (MCPOPTIONS-067). What
/// reads or writes these notes blocks and belongs on a background thread: [`AgentWriting::note`], [`AgentWriting::end`], [`Self::settle_notes`] and
/// [`EvaluationClearance::still_holds`].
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
    /// The notes in Rustide's private folder, or `None` while nothing is to be noted.
    notes: Option<AgentNotes>,
    /// The open solution, if any.
    solution: Option<PathBuf>,
    /// The notes that were made since the open solution was opened, by the names of their files. What is known here decides about them.
    noted: HashMap<String, Noted>,
    /// What people have accepted whose notes are still to be taken away.
    accepted: Vec<Acceptance>,
}

/// A note that was made in this session.
#[derive(Debug)]
struct Noted {
    /// The number of the last write that it was made for.
    number: u64,
    /// The files, when they count only because nobody knew what the projects read: the note goes once it is known that no project reads them.
    unsure_files: Option<PathSet>,
}

/// That a person takes a solution as it is.
#[derive(Debug)]
struct Acceptance {
    /// The solution file.
    solution: PathBuf,
    /// The number of the first write that the person has not accepted.
    since: u64,
}

impl GateState {
    /// Returns whether `change` makes a difference for the whole solution. The files that MSBuild takes by itself count also while no project is known.
    fn counts(&self, change: &AgentChange) -> bool {
        change.counts_always || self.inputs.values().any(|inputs| change.matters_for(inputs.as_ref()))
    }

    /// Returns whether `files` count only as long as nobody knows what each project reads.
    fn is_unsure(&self, files: &PathSet) -> bool {
        !self.inputs.values().flatten().any(|inputs| files.intersects(inputs))
    }

    /// Returns the names of the notes about files that no project reads, now that this is known.
    fn unneeded_notes(&self) -> Vec<String> {
        let is_unneeded = |noted: &Noted| {
            let is_written = !self.writing.contains_key(&noted.number);
            is_written && noted.unsure_files.as_ref().is_some_and(|files| self.is_unsure(files))
        };
        if self.noted.is_empty() || self.inputs.values().any(Option::is_none) {
            return Vec::new();
        }
        self.noted.iter().filter(|(_, noted)| is_unneeded(noted)).map(|(name, _)| name.clone()).collect()
    }

    /// Returns whether the note `name` is about something that a person who accepted everything before the write `since` has not seen.
    fn is_newer(&self, name: &str, since: u64) -> bool {
        self.noted.get(name).is_some_and(|noted| noted.number >= since || self.writing.contains_key(&noted.number))
    }
}

/// Which files something that an agent does changes.
#[derive(Debug, Clone, Default)]
pub struct AgentChange {
    /// The files, under every name that is known for them, unless the change counts always.
    files: PathSet,
    /// Whether the change counts for every evaluation: a file is among it that the build takes by its name, or nobody knows beforehand which files change.
    counts_always: bool,
    /// The files as they were named, for the folders that the change is noted for (MCPOPTIONS-067).
    names: Vec<PathBuf>,
    /// The folder of files that nobody knows beforehand.
    folder: Option<PathBuf>,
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
    /// The solution that the work is about, if one is open or is about to be.
    solution: Option<PathBuf>,
}

impl AgentChange {
    /// Returns the change of the files at `paths`.
    pub fn of_files(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        let names: Vec<PathBuf> = paths.into_iter().collect();
        if names.iter().any(|path| is_build_file(path)) {
            return Self { names, ..Self::of_unknown_files() };
        }
        Self { files: names.iter().cloned().collect(), names, ..Self::default() }
    }

    /// Returns the change of files that nobody knows beforehand.
    pub fn of_unknown_files() -> Self {
        Self { counts_always: true, ..Self::default() }
    }

    /// Returns the change of files in `folder` that nobody knows beforehand, such as by a checkout.
    pub fn of_unknown_files_in(folder: &Path) -> Self {
        Self { folder: Some(folder.to_path_buf()), ..Self::of_unknown_files() }
    }

    /// Adds what `other` changes, without the names, which only a note needs.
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

    /// Returns the followed folders of the files. This reads the disk.
    fn followed_folders(&self) -> Vec<PathBuf> {
        let mut parents: Vec<&Path> = self.names.iter().filter_map(|name| name.parent()).chain(self.folder.as_deref()).collect();
        parents.sort_unstable();
        parents.dedup();
        let of_links = self.names.iter().filter_map(|name| follow(name).parent().map(Path::to_path_buf));
        let mut folders: Vec<PathBuf> = parents.into_iter().map(follow).chain(of_links).collect();
        folders.sort_unstable();
        folders.dedup();
        folders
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
        let solution = self.0.lock().solution.clone();
        Ok(EvaluationClearance { gate: self.clone(), cause, work, solution })
    }

    /// Notes from now on what agents write in `private_folder`, so that later sessions and other Rustides know of it (MCPOPTIONS-067). When the system names
    /// no such folder, what agents write fails instead, as far as it counts.
    pub fn keep_notes(&self, private_folder: Option<&Path>) {
        self.0.lock().notes = Some(AgentNotes::new(private_folder));
    }

    /// Takes the solution at `solution_path` as the open one, or none.
    pub fn set_solution(&self, solution_path: Option<&Path>) {
        let mut state = self.0.lock();
        state.solution = solution_path.map(Path::to_path_buf);
        // From here on nothing is known about them but what is on the disk.
        state.noted.clear();
    }

    /// Returns whether [`Self::settle_notes`] would take something away.
    pub fn has_notes_to_settle(&self) -> bool {
        let state = self.0.lock();
        !state.accepted.is_empty() || !state.unneeded_notes().is_empty()
    }

    /// Takes away the notes about what a person has accepted, and about files that no project reads, now that this is known. When this returns, that is also
    /// done which another thread has begun.
    pub fn settle_notes(&self) {
        let Some(notes) = self.0.lock().notes.clone() else { return };
        let _turn = notes.take_turn();
        let (unneeded, accepted) = {
            let mut state = self.0.lock();
            (state.unneeded_notes(), mem::take(&mut state.accepted))
        };
        self.forget(&notes, unneeded);
        for acceptance in accepted {
            match notes.names_for(&NotedPlace::of_solution(&acceptance.solution)) {
                Ok(names) => {
                    let state = self.0.lock();
                    let seen = names.into_iter().filter(|name| !state.is_newer(name, acceptance.since)).collect();
                    drop(state);
                    self.forget(&notes, seen);
                }
                Err(error) => tracing::warn!(%error, "the notes about what AI agents have written could not be read"),
            }
        }
    }

    /// Takes away the notes in the files `names`.
    fn forget(&self, notes: &AgentNotes, names: Vec<String>) {
        for name in names {
            notes.remove(&name);
            self.0.lock().noted.remove(&name);
        }
    }

    /// Returns whether there are notes for the solution at `solution`, or something that nobody can read. Those that were made while it was open are left
    /// out, because the gate itself knows about them.
    fn is_noted(&self, solution: &Path) -> bool {
        let Some(notes) = self.0.lock().notes.clone() else { return false };
        let place = NotedPlace::of_solution(solution);
        let _turn = notes.take_turn();
        let names = match notes.names_for(&place) {
            Ok(names) => names,
            Err(error) => {
                tracing::warn!(%error, "the notes about what AI agents have written could not be read");
                return true;
            }
        };
        let open = self.0.lock().solution.clone();
        let is_open = open.is_some_and(|path| follow(&path) == place.path());
        let state = self.0.lock();
        names.iter().any(|name| !is_open || !state.noted.contains_key(name))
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
            EvaluationWork::Load | EvaluationWork::Build | EvaluationWork::Run => changes.any(|change| state.counts(change)),
        }
    }
}

impl AgentWriting {
    /// Returns whether [`Self::note`] has anything to do, which nobody has to wait for otherwise.
    pub fn has_to_be_noted(&self) -> bool {
        let state = self.gate.0.lock();
        state.notes.is_some() && state.writing.get(&self.number).is_some_and(|change| state.counts(change))
    }

    /// Notes the write in Rustide's private folder, if it counts, for the open solution and for those near its files (MCPOPTIONS-067). This is done before the
    /// writing begins. It writes to the disk, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns what an agent is told when that is not possible. Then the agent must not write. What a person does goes on.
    pub fn note(&self) -> Result<(), AgentNoteError> {
        let (notes, change, solution) = {
            let state = self.gate.0.lock();
            let Some((notes, change)) = state.notes.clone().zip(state.writing.get(&self.number)) else { return Ok(()) };
            if !state.counts(change) {
                return Ok(());
            }
            (notes, change.clone(), state.solution.clone())
        };
        let is_unsure = !change.counts_always && self.gate.0.lock().is_unsure(&change.files);
        let files = if is_unsure { change.names.iter().map(|name| follow(name)).collect() } else { Vec::new() };
        let place = solution.as_deref().map(|path| NotedPlace::of_solution(path).path().to_path_buf());
        let note = AgentNote { kind: NoteKind::Projects, place, folders: change.followed_folders(), files };
        let _turn = notes.take_turn();
        let name = notes.keep(&note).map_err(|error| {
            tracing::warn!(%error, "what an AI agent writes could not be noted");
            AgentNoteError::Projects
        })?;
        let mut state = self.gate.0.lock();
        // A solution that was opened meanwhile has to find the note as any other.
        if state.solution == solution {
            state.noted.insert(name, Noted { number: self.number, unsure_files: is_unsure.then_some(change.files) });
        }
        Ok(())
    }

    /// Ends the write. When a person has gone on meanwhile, in this Rustide or in another one, the note was taken away, and it is made again, because that
    /// person has not seen what was written. This reads and writes the disk, so it belongs on a background thread. Dropping the value does the same for this
    /// session alone.
    pub fn end(self) {
        if let Err(error) = self.note() {
            tracing::warn!(%error, "what was written counts in this session only");
        }
        let gate = self.gate.clone();
        drop(self);
        if gate.has_notes_to_settle() {
            gate.settle_notes();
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
    /// Returns the same clearance for the solution at `solution_path`, which is about to be opened.
    #[must_use]
    pub fn for_solution(self, solution_path: &Path) -> Self {
        Self { solution: Some(solution_path.to_path_buf()), ..self }
    }

    /// Returns whether [`Self::still_holds`] looks at the notes on the disk, so that somebody on the user interface thread has it asked in the background
    /// before the work begins. A person never has to wait for that.
    pub fn has_to_look(&self) -> bool {
        self.cause != EvaluationCause::Person && self.gate.0.lock().notes.is_some()
    }

    /// Checks again whether the work may begin: an agent can have written something since the clearance was given, also in another Rustide or in an earlier
    /// session. This reads the disk, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns what [`EvaluationGate::decide`] says now.
    pub fn still_holds(&self) -> Result<(), EvaluationRefusal> {
        self.settle();
        let is_noted = || self.has_to_look() && self.solution.as_deref().is_some_and(|solution| self.gate.is_noted(solution));
        self.gate.decide(self.cause, self.work.clone())?;
        match self.cause {
            EvaluationCause::Agent { may_open_solutions: false, .. } if is_noted() => Err(EvaluationRefusal::NeedsOpenSolutions),
            EvaluationCause::Rustide if is_noted() => Err(EvaluationRefusal::Waits),
            EvaluationCause::Person | EvaluationCause::Agent { .. } | EvaluationCause::Rustide => Ok(()),
        }
    }

    /// Takes away the notes about what people have accepted, before anything is read for this work.
    pub(crate) fn settle(&self) {
        self.gate.settle_notes();
    }

    /// Forgets what agents have written, because the whole solution is evaluated right now for a person, who takes it as it is. What is still being written
    /// goes on counting. This does nothing when somebody else is behind the work or when it is not about the whole solution. The notes for the solution go with
    /// the next [`EvaluationGate::settle_notes`].
    pub fn accept_changes(&self) {
        let is_whole = matches!(self.work, EvaluationWork::Load | EvaluationWork::Build);
        if self.cause == EvaluationCause::Person && is_whole {
            let mut state = self.gate.0.lock();
            state.written = AgentChange::default();
            if let Some(solution) = self.solution.clone().filter(|_| state.notes.is_some()) {
                let since = state.next_write;
                state.accepted.push(Acceptance { solution, since });
            }
        }
    }

    /// Returns the clearance for doing the same again without anybody asking for it, such as in a language host that was started again.
    ///
    /// # Errors
    ///
    /// Returns that it has to wait while what an agent has written stands in the way (MCPOPTIONS-065).
    pub(crate) fn for_repeating(&self) -> Result<Self, EvaluationRefusal> {
        let repeated = Self { cause: EvaluationCause::Rustide, ..self.clone() };
        repeated.still_holds()?;
        Ok(repeated)
    }
}

#[cfg(test)]
#[path = "../tests/unit/evaluation_gate.rs"]
mod tests;
