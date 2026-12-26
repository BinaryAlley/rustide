//! The [`ReadingGuard`] type.

use std::{
    collections::{BTreeSet, HashMap},
    mem,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use rustide_platform::PathDestination;
use rustide_workspace::{EvaluationGate, RepositoryFinder, RepositoryNote, WriteMark};

use crate::{RepositoryReader, agent_reach::AgentReach, git_configuration::ProgramUse, known_repository::repository_top_folder};

/// How long it is known whether a write in a repository has to be noted. An agent that writes a thousand files has Git asked once for many of them.
const KNOWN_FOR: Duration = Duration::from_secs(1);

/// Tells whether Rustide may read a Git repository by itself, or has to wait for a person, because an AI agent has written something and Git would run a
/// program for reading that an agent could have changed (GITBASE-103).
///
/// What agents have written it learns from the application's [`EvaluationGate`], for which it also says in which repositories a write is noted. As long as no
/// agent has written anything, Git is asked for nothing.
#[derive(Debug)]
pub(crate) struct ReadingGuard {
    /// What knows of the writes.
    gate: EvaluationGate,
    /// What reads the configuration.
    reader: Arc<dyn RepositoryReader>,
    /// What changes.
    state: Mutex<GuardState>,
    /// Held while notes are taken away, so that nobody else finds them meanwhile.
    settling: Mutex<()>,
}

/// What a [`ReadingGuard`] knows.
#[derive(Debug, Default)]
struct GuardState {
    /// Whether agents may run programs, so that nothing waits.
    may_run_programs: bool,
    /// The folder whose repository is shown.
    shown_folder: Option<PathBuf>,
    /// When a person last went on, by a folder in the repository, and by its followed top folder once that is known.
    gone_on: HashMap<PathBuf, WriteMark>,
    /// The folders in whose repositories a person has gone on whose notes are still to be taken away.
    unsettled: Vec<(PathBuf, WriteMark)>,
    /// How often something that had to wait may have become free.
    release_count: u64,
    /// Where a write has to be noted, by the top folder, and when that was looked up.
    known: HashMap<PathBuf, (Instant, bool)>,
}

/// What a [`ReadingGuard`] has found out about a repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LookedUp {
    /// No agent had written anything at this moment, so nobody has asked Git what it would run.
    NobodyWrote(WriteMark),
    /// Rustide may read, whatever agents have written.
    MayRead,
    /// Rustide has to wait for a person.
    Waits,
}

impl GuardState {
    /// Takes in that a person has gone on at `mark` in the repository that `folder` belongs to.
    fn go_on_at(&mut self, folder: PathBuf, mark: WriteMark) {
        let known = self.gone_on.entry(folder).or_default();
        *known = mark.max(*known);
    }

    /// Returns when a person last went on in the repository that `folders` belong to.
    fn mark_for(&self, folders: [&Path; 2]) -> WriteMark {
        folders.into_iter().filter_map(|folder| self.gone_on.get(folder)).max().copied().unwrap_or_default()
    }
}

impl ReadingGuard {
    /// Creates the guard for repositories that `reader` reads, which learns from `gate` what agents have written.
    pub(crate) fn new(gate: EvaluationGate, reader: Arc<dyn RepositoryReader>) -> Arc<Self> {
        let guard = Arc::new(Self { gate, reader, state: Mutex::default(), settling: Mutex::default() });
        let weak: Weak<Self> = Arc::downgrade(&guard);
        let finder: Weak<dyn RepositoryFinder> = weak;
        guard.gate.set_repository_finder(finder);
        guard
    }

    /// Takes in whether agents may run programs. Then nothing waits, and nothing is ended by that.
    pub(crate) fn set_may_run_programs(&self, may_run_programs: bool) {
        let mut state = self.state.lock();
        if may_run_programs && !state.may_run_programs {
            state.release_count = state.release_count.saturating_add(1);
        }
        state.may_run_programs = may_run_programs;
    }

    /// Takes in that the repository of `folder` is shown, or none.
    pub(crate) fn show(&self, folder: Option<&Path>) {
        self.state.lock().shown_folder = folder.map(Path::to_path_buf);
    }

    /// Takes in that a person goes on in the repository that `folders` are in: what agents have written up to now no longer counts there. [`Self::settle`] does
    /// the rest in the background.
    pub(crate) fn go_on(&self, folders: impl IntoIterator<Item = PathBuf>) {
        let mark = self.gate.mark();
        let mut state = self.state.lock();
        for folder in folders {
            state.go_on_at(folder.clone(), mark);
            state.unsettled.push((folder, mark));
        }
        state.release_count = state.release_count.saturating_add(1);
    }

    /// Takes away the notes for the repositories where a person has gone on. When this returns, that is also done which another thread has begun. This reads
    /// and writes the disk, so it belongs on a background thread.
    pub(crate) fn settle(&self) {
        let _settling = self.settling.lock();
        let unsettled = mem::take(&mut self.state.lock().unsettled);
        for (folder, mark) in unsettled {
            if let Some(top_folder) = top_folder_around(&folder) {
                self.gate.forget_repository(&top_folder, mark);
                self.state.lock().go_on_at(top_folder, mark);
            }
        }
    }

    /// Returns a number that grows when something that had to wait may have become free.
    pub(crate) fn release_count(&self) -> u64 {
        self.state.lock().release_count
    }

    /// Returns whether [`Self::look_up`] has anything to look at.
    pub(crate) fn has_to_look(&self) -> bool {
        !self.state.lock().may_run_programs && (self.gate.keeps_notes() || self.gate.has_written_since(WriteMark::default()))
    }

    /// Returns whether an agent has written something since `mark`, or is writing.
    pub(crate) fn has_written_since(&self, mark: WriteMark) -> bool {
        self.gate.has_written_since(mark)
    }

    /// Finds out whether Rustide may read the repository that `folder` is in. This reads the disk and can run Git, so it belongs on a background thread.
    pub(crate) fn look_up(&self, folder: &Path) -> LookedUp {
        self.settle();
        let now = self.gate.mark();
        // Without a repository Git runs nothing.
        let Some(top_folder) = top_folder_around(folder) else { return LookedUp::MayRead };
        let (may_run_programs, gone_on) = {
            let state = self.state.lock();
            (state.may_run_programs, state.mark_for([folder, &top_folder]))
        };
        if may_run_programs {
            return LookedUp::MayRead;
        }
        let noted = self.gate.repository_note(&top_folder);
        if noted.is_none() && !self.gate.has_written_since(gone_on) {
            return LookedUp::NobodyWrote(now);
        }
        if self.asks_configuration(&top_folder, noted, false) { LookedUp::Waits } else { LookedUp::MayRead }
    }

    /// Returns whether the configuration of the repository with the top folder `top_folder` names a program for reading that agents could change, or with
    /// `counts_added` whether they could add one. `noted` says what else than the folders of this session they could use. When nobody can say, it is so, except
    /// that a Git that is not there runs nothing for reading.
    fn asks_configuration(&self, top_folder: &Path, noted: Option<RepositoryNote>, counts_added: bool) -> bool {
        let RepositoryNote { mut folders, is_unreadable } = noted.unwrap_or_default();
        folders.extend(self.gate.agent_folders());
        let Some(reach) = AgentReach::of_folders(top_folder, (!is_unreadable).then_some(folders)) else { return true };
        match self.reader.read_configuration(top_folder) {
            Ok(settings) => settings.names_changeable_program(&reach, ProgramUse::Reading) || (counts_added && settings.takes_in_changeable_file(&reach)),
            Err(problem) => {
                tracing::warn!(%problem, "nobody knows which programs Git would run for reading");
                // A note is made all the same, because Git can be there in a later session.
                counts_added || !self.reader.is_git_missing()
            }
        }
    }

    /// Returns whether a write in the repository with the top folder `top_folder` has to be noted.
    fn has_to_note(&self, top_folder: &Path) -> bool {
        let known = self.state.lock().known.get(top_folder).copied();
        if let Some((looked_up, has_to)) = known
            && looked_up.elapsed() < KNOWN_FOR
        {
            return has_to;
        }
        let looked_up = Instant::now();
        let has_to = self.asks_configuration(top_folder, None, true);
        self.state.lock().known.insert(top_folder.to_path_buf(), (looked_up, has_to));
        has_to
    }
}

impl RepositoryFinder for ReadingGuard {
    fn repositories_to_note(&self, paths: &[PathBuf]) -> Vec<PathBuf> {
        let shown = self.state.lock().shown_folder.clone();
        // Files beside each other are in the same repository, unless one of them is a folder or a link.
        let folders: BTreeSet<PathBuf> = paths.iter().map(|path| existing_folder(path)).chain(shown).collect();
        let top_folders: BTreeSet<PathBuf> = folders.iter().filter_map(|folder| top_folder_around(folder)).collect();
        top_folders.into_iter().filter(|top_folder| self.has_to_note(top_folder)).collect()
    }
}

/// Returns the followed folder that `path` is or lies in, the nearest one that is there.
fn existing_folder(path: &Path) -> PathBuf {
    let destination = PathDestination::of(path);
    let followed = destination.path().unwrap_or(path);
    followed.ancestors().find(|ancestor| ancestor.is_dir()).unwrap_or(followed).to_path_buf()
}

/// Returns the followed top folder of the repository that `folder` lies in, wherever its name leads, or `None` when it lies in none.
fn top_folder_around(folder: &Path) -> Option<PathBuf> {
    repository_top_folder(&existing_folder(folder))
}

#[cfg(test)]
#[path = "../tests/unit/reading_guard.rs"]
mod tests;
