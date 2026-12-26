//! The [`EvaluationGate`] type.

use std::{
    collections::{HashMap, HashSet},
    mem,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
};

use parking_lot::Mutex;
use rustide_platform::PathSet;

use crate::{
    AgentNoteError, EvaluationCause, EvaluationRefusal, EvaluationWork, RepositoryFinder,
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
/// Reading a Git repository can run programs too, which is for the Git feature to judge (GITBASE-103). For that the gate tells whether an agent has written
/// anything at all since a moment ([`Self::mark`]), and keeps the notes for the repositories that a [`RepositoryFinder`] names.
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
    /// The notes that are settled but could not be deleted, by the names of their files. They count no longer in this session, until an agent makes them
    /// again.
    undeletable: HashSet<String>,
    /// What people have accepted whose notes are still to be taken away.
    accepted: Vec<Acceptance>,
    /// How often a write of an agent has begun or ended.
    activity: u64,
    /// The folders that agents could use in this session: those of the solutions, and those that agents were given.
    agent_folders: Vec<PathBuf>,
    /// What knows for which repositories a write is noted.
    repositories: Option<Weak<dyn RepositoryFinder>>,
}

/// A moment, for asking later whether an agent has written something since then. The default lies before everything.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct WriteMark {
    /// How often a write of an agent had begun or ended.
    activity: u64,
    /// The number of the next write.
    next_write: u64,
}

/// That an agent has written something in a Git repository, maybe in an earlier session or in another Rustide (GITBASE-103).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepositoryNote {
    /// The folders that agents could use outside the repository.
    pub folders: Vec<PathBuf>,
    /// Whether a note cannot be read, so that nobody knows these folders.
    pub is_unreadable: bool,
}

/// A note that was made in this session.
#[derive(Debug)]
struct Noted {
    /// The kind of the note.
    kind: NoteKind,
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

    /// Takes in that the note `name` was made for `noted`. It counts from now on, also when it was settled before.
    fn take_note(&mut self, name: String, noted: Noted) {
        self.undeletable.remove(&name);
        self.noted.insert(name, noted);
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

    /// Takes the solution at `solution_path` as the open one, or none. Agents may use its folder.
    pub fn set_solution(&self, solution_path: Option<&Path>) {
        self.add_agent_folders(solution_path.and_then(Path::parent).map(Path::to_path_buf));
        let mut state = self.0.lock();
        state.solution = solution_path.map(Path::to_path_buf);
        // From here on nothing is known about them but what is on the disk.
        state.noted.retain(|_, noted| noted.kind != NoteKind::Projects);
    }

    /// Takes in that agents may use `folders`. What an agent has written there counts also when it may use them no longer.
    pub fn add_agent_folders(&self, folders: impl IntoIterator<Item = PathBuf>) {
        let mut state = self.0.lock();
        state.agent_folders.extend(folders);
        state.agent_folders.sort_unstable();
        state.agent_folders.dedup();
    }

    /// Returns the folders that agents could use in this session.
    pub fn agent_folders(&self) -> Vec<PathBuf> {
        self.0.lock().agent_folders.clone()
    }

    /// Asks `finder` from now on for which repositories a write is noted (GITBASE-103), as long as somebody else keeps it.
    pub fn set_repository_finder(&self, finder: Weak<dyn RepositoryFinder>) {
        self.0.lock().repositories = Some(finder);
    }

    /// Returns whether notes are kept, so that there can be some from another session.
    pub fn keeps_notes(&self) -> bool {
        self.0.lock().notes.is_some()
    }

    /// Returns this moment.
    pub fn mark(&self) -> WriteMark {
        let state = self.0.lock();
        WriteMark { activity: state.activity, next_write: state.next_write }
    }

    /// Returns whether an agent has written something since `mark`, or is writing.
    pub fn has_written_since(&self, mark: WriteMark) -> bool {
        let state = self.0.lock();
        state.activity > mark.activity || !state.writing.is_empty()
    }

    /// Returns what is noted for the repository with the top folder `top_folder`, or `None` when nothing is (GITBASE-103). This reads the disk, so it belongs
    /// on a background thread.
    pub fn repository_note(&self, top_folder: &Path) -> Option<RepositoryNote> {
        let notes = self.0.lock().notes.clone()?;
        let _turn = notes.take_turn();
        let mut found = match notes.notes_for(&NotedPlace::of_repository(top_folder)) {
            Ok(found) => found,
            Err(error) => {
                tracing::warn!(%error, "the notes about what AI agents have written could not be read");
                return Some(RepositoryNote { folders: Vec::new(), is_unreadable: true });
            }
        };
        {
            let state = self.0.lock();
            found.retain(|each| !state.undeletable.contains(&each.name));
        }
        if found.is_empty() {
            return None;
        }
        let is_unreadable = found.iter().any(|each| each.note.is_none());
        Some(RepositoryNote { folders: found.into_iter().filter_map(|each| each.note).flat_map(|note| note.folders).collect(), is_unreadable })
    }

    /// Takes away the notes for the repository with the top folder `top_folder`, because a person has gone on there at `mark`. What was written after that, or
    /// is still being written, stays noted. This writes to the disk, so it belongs on a background thread.
    pub fn forget_repository(&self, top_folder: &Path, mark: WriteMark) {
        let Some(notes) = self.0.lock().notes.clone() else { return };
        let _turn = notes.take_turn();
        self.forget_older(&notes, &NotedPlace::of_repository(top_folder), mark.next_write);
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
            self.forget_older(&notes, &NotedPlace::of_solution(&acceptance.solution), acceptance.since);
        }
    }

    /// Takes away the notes for `place`, except those about the write with the number `since`, later ones, and what is still being written.
    fn forget_older(&self, notes: &AgentNotes, place: &NotedPlace, since: u64) {
        match notes.names_for(place) {
            Ok(names) => {
                let state = self.0.lock();
                let seen = names.into_iter().filter(|name| !state.is_newer(name, since)).collect();
                drop(state);
                self.forget(notes, seen);
            }
            Err(error) => tracing::warn!(%error, "the notes about what AI agents have written could not be read"),
        }
    }

    /// Takes away the notes in the files `names`. One that cannot be deleted counts no longer in this session.
    fn forget(&self, notes: &AgentNotes, names: Vec<String>) {
        for name in names {
            let is_gone = notes.remove(&name);
            let mut state = self.0.lock();
            state.noted.remove(&name);
            if !is_gone {
                state.undeletable.insert(name);
            }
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
        let is_known = |name: &String| state.undeletable.contains(name) || (is_open && state.noted.contains_key(name));
        !names.iter().all(is_known)
    }

    /// Notes that an agent begins to write what `change` names. It counts from now on until a person evaluates the whole solution after the returned value
    /// was dropped.
    pub fn begin_writing(&self, change: AgentChange) -> AgentWriting {
        let mut state = self.0.lock();
        let number = state.next_write;
        state.next_write = number.saturating_add(1);
        state.activity = state.activity.saturating_add(1);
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
        state.notes.is_some() && state.writing.get(&self.number).is_some_and(|change| state.repositories.is_some() || state.counts(change))
    }

    /// Notes the write in Rustide's private folder, if it counts, for the open solution and for those near its files (MCPOPTIONS-067), and for the repositories
    /// where it could change what Git runs for reading (GITBASE-103). This is done before the writing begins. It reads and writes the disk and can run Git, so
    /// it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns what an agent is told when that is not possible. Then the agent must not write. What a person does goes on.
    pub fn note(&self) -> Result<(), AgentNoteError> {
        let (notes, change) = {
            let state = self.gate.0.lock();
            let Some((notes, change)) = state.notes.clone().zip(state.writing.get(&self.number)) else { return Ok(()) };
            (notes, change.clone())
        };
        let for_projects = self.note_for_projects(&notes, &change);
        // Both are noted as far as that is possible, because a person's save goes on without a note.
        let for_repositories = self.note_for_repositories(&notes, &change);
        for_projects.and(for_repositories)
    }

    /// Notes `change` in `notes` for solutions, if it counts for them.
    ///
    /// # Errors
    ///
    /// Returns [`AgentNoteError::Projects`] when that is not possible.
    fn note_for_projects(&self, notes: &AgentNotes, change: &AgentChange) -> Result<(), AgentNoteError> {
        let solution = {
            let state = self.gate.0.lock();
            if !state.counts(change) {
                return Ok(());
            }
            state.solution.clone()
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
            let unsure_files = is_unsure.then(|| change.files.clone());
            state.take_note(name, Noted { kind: NoteKind::Projects, number: self.number, unsure_files });
        }
        Ok(())
    }

    /// Notes `change` in `notes` for the repositories that need it.
    ///
    /// # Errors
    ///
    /// Returns [`AgentNoteError::Repository`] when that is not possible.
    fn note_for_repositories(&self, notes: &AgentNotes, change: &AgentChange) -> Result<(), AgentNoteError> {
        let finder = self.gate.0.lock().repositories.as_ref().and_then(Weak::upgrade);
        let Some(finder) = finder else { return Ok(()) };
        let paths: Vec<PathBuf> = change.names.iter().chain(&change.folder).cloned().collect();
        let top_folders = finder.repositories_to_note(&paths);
        if top_folders.is_empty() {
            return Ok(());
        }
        let folders: Vec<PathBuf> = self.gate.agent_folders().iter().map(|folder| follow(folder)).collect();
        let _turn = notes.take_turn();
        for top_folder in top_folders {
            let note = AgentNote { kind: NoteKind::Repository, place: Some(follow(&top_folder)), folders: folders.clone(), files: Vec::new() };
            let name = notes.keep(&note).map_err(|error| {
                tracing::warn!(%error, "what an AI agent writes in a repository could not be noted");
                AgentNoteError::Repository
            })?;
            self.gate.0.lock().take_note(name, Noted { kind: NoteKind::Repository, number: self.number, unsure_files: None });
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
        state.activity = state.activity.saturating_add(1);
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
