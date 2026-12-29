//! What a change of packages needs from the feature that restores them: [`PackageTurns`], [`PackageTurn`] and [`PackageRestoreEnd`]. The feature that restores
//! brings it with [`set_package_turns`], and the feature that changes packages gets it with [`package_turns`].

use std::rc::Rc;

use async_channel::{Receiver, Sender};
use gpui::{App, Global, Task};
use rustide_commands::CommandOrigin;

/// The right to be the only one that builds, restores or changes packages in the open solution (NUGET-058). It ends when it is dropped, and at once when the
/// solution is closed.
#[derive(Debug)]
pub struct PackageTurn {
    /// Tells the feature that restores that it was dropped, by closing.
    _release: Sender<()>,
}

/// How a restore within a [`PackageTurn`] ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageRestoreEnd {
    /// All packages are there.
    Succeeded,
    /// Some could not be restored.
    Failed {
        /// Why, in the words of NuGet, each once.
        reasons: Vec<String>,
    },
    /// Somebody has cancelled it.
    Cancelled,
}

/// How the feature that restores lets another one change the packages of the open solution, one change at a time (NUGET-053, NUGET-058).
///
/// Whoever changes packages waits for [`Self::take_turn`] and keeps the turn until everything is done. Meanwhile builds wait as for a restore, and nothing but
/// [`Self::restore`] restores. Without a turn none of the others is called.
pub trait PackageTurns {
    /// Checks whether packages can be restored in the open solution at all, whatever runs now. Without that no change is begun.
    ///
    /// # Errors
    ///
    /// Returns why not: there is no solution, or restoring is switched off.
    fn check(&self, app: &App) -> Result<(), String>;

    /// Waits until no build, no restore and no other change runs. The channel gives the turn, or closes when the solution is closed before. Dropping the
    /// channel gives the place in the queue up.
    fn take_turn(&self, app: &mut App) -> Receiver<PackageTurn>;

    /// Finds out in the background whether packages were not restored yet or are out of date (RESTORE-003).
    fn needs_restore(&self, app: &mut App) -> Task<bool>;

    /// Restores the packages on behalf of `origin`. The channel gives how that ended, or closes when the solution is closed before.
    ///
    /// # Errors
    ///
    /// Returns why nothing is restored: `origin` lacks a permission by now (RESTORE-048, NUGET-067), or what an agent has written waits for a person.
    fn restore(&self, origin: CommandOrigin, app: &mut App) -> Result<Receiver<PackageRestoreEnd>, String>;

    /// Cancels the restore that runs, if one does (NUGET-056).
    fn cancel_restore(&self, app: &mut App);
}

/// The application's [`PackageTurns`].
struct MainPackageTurns(Rc<dyn PackageTurns>);

impl Global for MainPackageTurns {}

impl PackageTurn {
    /// Creates a turn with what closes when it is dropped.
    pub fn new() -> (Self, Receiver<()>) {
        let (release, released) = async_channel::bounded(1);
        (Self { _release: release }, released)
    }
}

/// Makes `turns` what [`package_turns`] returns. Only the feature that restores calls this.
pub fn set_package_turns(app: &mut App, turns: Rc<dyn PackageTurns>) {
    app.set_global(MainPackageTurns(turns));
}

/// Returns what lets packages be changed, or `None` when Rustide runs without the feature that restores them.
pub fn package_turns(app: &App) -> Option<Rc<dyn PackageTurns>> {
    app.try_global::<MainPackageTurns>().map(|main| Rc::clone(&main.0))
}
