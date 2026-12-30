//! The [`RegionMemory`] type.

use std::{
    mem,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use async_channel::Receiver;
use gpui::{App, AppContext as _, Global, Task};
use rustide_editor::RegionPlace;
use rustide_user_interface::{ExitWork, RegistrationError, RenamedFiles, SolutionState, register_exit_work};
use rustide_workspace::{RegionChoice, RegionsOfFile, RememberedRegions, SolutionStateFolder};

use crate::region_keeper::RegionKeeper;

/// How long Rustide waits at its end until what is remembered was written.
const WRITING_PATIENCE: Duration = Duration::from_secs(5);

/// Which `#region` blocks the user has expanded or collapsed in which files (EDITOR-151): with a solution what belongs to it, which is kept in its state folder
/// (SOLSTATE-019), and without one what Rustide remembers while it runs.
#[derive(Debug)]
pub(crate) struct RegionMemory {
    /// What the user did while no solution was open.
    without_solution: RememberedRegions,
    /// What belongs to the open solution, while one is open that remembers things.
    solution: Option<SolutionRegions>,
    /// What reads and writes.
    keeper: RegionKeeper,
}

/// What is remembered for the open solution.
#[derive(Debug)]
struct SolutionRegions {
    /// Where it is kept.
    folder: SolutionStateFolder,
    /// Whether it is read and written. When an agent opened the solution, blocks start as in a file that was never seen, and nothing is written.
    is_kept: bool,
    /// The blocks. While they are being read, what the user has done meanwhile.
    regions: RememberedRegions,
    /// What the user has done while they are being read, in that order. It is done to them again once they were read, because only then it is known what it
    /// changes: a block that was collapsed again, or a file with another name.
    meanwhile: Vec<RegionChange>,
    /// Closes once they were read; `None` from then on.
    reading: Option<Receiver<()>>,
}

/// Something that changes what is remembered.
#[derive(Debug)]
enum RegionChange {
    /// The user has expanded or collapsed blocks.
    Chosen {
        /// The file.
        path: PathBuf,
        /// The blocks, and what the user has made of each.
        chosen: Vec<(RegionPlace, RegionChoice)>,
        /// The choice that is remembered, because it differs from how blocks start. The other one lets go of it.
        remembered: RegionChoice,
    },
    /// A file or folder has another name.
    Renamed {
        /// The path before.
        old: PathBuf,
        /// The path now.
        new: PathBuf,
    },
}

impl RegionChange {
    /// Changes `regions`, and returns whether that made a difference.
    fn apply(&self, regions: &mut RememberedRegions) -> bool {
        match self {
            Self::Chosen { path, chosen, remembered } => regions.change(path, |of_file| {
                chosen.iter().fold(false, |has_changed, (place, choice)| {
                    let is_new = if choice == remembered { of_file.insert(place.clone(), *remembered) } else { of_file.remove(place, *remembered) };
                    has_changed || is_new
                })
            }),
            Self::Renamed { old, new } => regions.follow_rename(old, new),
        }
    }
}

impl Global for RegionMemory {}

impl RegionMemory {
    /// Begins to remember, and to follow which solution is open.
    ///
    /// # Errors
    ///
    /// Returns the error of [`register_exit_work`] when this was called before.
    pub(crate) fn register(app: &mut App) -> Result<(), RegistrationError> {
        let finish = Rc::new(|finish_app: &mut App| {
            let written = finish_app.try_global::<Self>().map(|memory| memory.keeper.finish());
            finish_app.background_spawn(async move {
                let Some(written) = written else { return Ok(()) };
                written.recv().await.map_err(|_| "it is not remembered any more which regions are expanded".to_owned())
            })
        });
        register_exit_work(app, ExitWork { name: "Regions", limit: WRITING_PATIENCE, finish })?;
        let keeper = RegionKeeper::new(app);
        app.set_global(Self { without_solution: RememberedRegions::default(), solution: None, keeper });
        app.observe_global::<SolutionState>(Self::follow_solution).detach();
        RenamedFiles::follow(app, |old, new, follower_app| {
            Self::change(follower_app, RegionChange::Renamed { old: old.to_path_buf(), new: new.to_path_buf() });
        });
        Self::follow_solution(app);
        Ok(())
    }

    /// Returns what is done once [`RegionMemory::of_file`] knows what belongs to the solution that is open now.
    pub(crate) fn loaded(app: &mut App) -> Task<()> {
        // A document can come back with its solution before anybody was told that this one is open.
        Self::follow_solution(app);
        let reading = app.try_global::<Self>().and_then(|memory| memory.solution.as_ref()?.reading.clone());
        reading.map_or_else(
            || Task::ready(()),
            |reading| {
                app.background_spawn(async move {
                    // Nothing is ever sent: the channel closes.
                    if reading.recv().await.is_ok() {
                        tracing::debug!("somebody told that the regions of a solution were read");
                    }
                })
            },
        )
    }

    /// Returns what the user has expanded and collapsed in the file at `path`, or `None` when nothing is remembered of it.
    pub(crate) fn of_file(app: &App, path: &Path) -> Option<Arc<RegionsOfFile>> {
        let memory = app.try_global::<Self>()?;
        memory.solution.as_ref().map_or(&memory.without_solution, |solution| &solution.regions).of_file(path).cloned()
    }

    /// Takes over what the user has made of the blocks `chosen` of the file at `path`. Only `remembered` is remembered, the choice that differs from how blocks
    /// start; the other one lets go of it.
    pub(crate) fn choose(app: &mut App, path: &Path, chosen: Vec<(RegionPlace, RegionChoice)>, remembered: RegionChoice) {
        Self::change(app, RegionChange::Chosen { path: path.to_path_buf(), chosen, remembered });
    }

    /// Lets `change` change what is remembered right now. That is written when it belongs to a solution.
    fn change(app: &mut App, change: RegionChange) {
        if !app.has_global::<Self>() {
            return;
        }
        Self::follow_solution(app);
        let memory = app.global_mut::<Self>();
        let Some(solution) = memory.solution.as_mut() else {
            change.apply(&mut memory.without_solution);
            return;
        };
        let has_changed = change.apply(&mut solution.regions);
        if solution.reading.is_some() {
            // What the file has is not known yet, so this is written afterwards.
            solution.meanwhile.push(change);
        } else if has_changed && solution.is_kept {
            memory.keeper.write(solution.folder.clone(), solution.regions.clone());
        }
    }

    /// Takes over which solution is open. What belongs to the one before goes, and what belongs to the new one is read.
    fn follow_solution(app: &mut App) {
        let folder = SolutionState::folder(app);
        let Some(memory) = app.try_global::<Self>() else { return };
        if folder.as_ref().map(SolutionStateFolder::path) == memory.solution.as_ref().map(|solution| solution.folder.path()) {
            return;
        }
        let is_kept = !SolutionState::is_opened_by_agent(app);
        let solution = folder.map(|folder| {
            if !is_kept {
                return SolutionRegions { folder, is_kept, regions: RememberedRegions::default(), meanwhile: Vec::new(), reading: None };
            }
            let stored = memory.keeper.read(folder.clone());
            let (done, reading) = async_channel::bounded::<()>(1);
            let path = folder.path().to_path_buf();
            app.spawn(async move |task_app| {
                // The channel closes without a word only when Rustide ends.
                let Ok(kept) = stored.recv().await else { return };
                task_app.update(|update_app| Self::take_kept(&path, kept, update_app));
                drop(done);
            })
            .detach();
            SolutionRegions { folder, is_kept, regions: RememberedRegions::default(), meanwhile: Vec::new(), reading: Some(reading) }
        });
        app.global_mut::<Self>().solution = solution;
    }

    /// Takes `kept`, what the solution with the state folder `path` has, and does to it what the user has done meanwhile (SOLSTATE-019).
    fn take_kept(path: &PathBuf, mut kept: RememberedRegions, app: &mut App) {
        let memory = app.global_mut::<Self>();
        let Some(solution) = memory.solution.as_mut().filter(|solution| solution.reading.is_some() && solution.folder.path() == path) else { return };
        solution.reading = None;
        let mut has_changed = false;
        for change in mem::take(&mut solution.meanwhile) {
            has_changed |= change.apply(&mut kept);
        }
        solution.regions = kept;
        if has_changed {
            memory.keeper.write(solution.folder.clone(), solution.regions.clone());
        }
    }
}
