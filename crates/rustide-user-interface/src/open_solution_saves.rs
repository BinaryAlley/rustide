//! The [`OpenSolutionSaves`] type.

use std::path::Path;

use gpui::{App, Global};
use rustide_commands::CommandOrigin;
use rustide_workspace::SolutionSaves;

use crate::{CommandDispatcher, Evaluations, SystemEncoding};

/// Where the temporary files of saves go while the open solution is open (FILECMD-044). [`crate::SolutionService`] says which that is.
///
/// Whoever writes a file of the user takes the value with [`OpenSolutionSaves::now`] on the user interface thread and lets it go along to the background thread
/// that writes.
#[derive(Debug, Default)]
pub struct OpenSolutionSaves(SolutionSaves);

impl Global for OpenSolutionSaves {}

impl OpenSolutionSaves {
    /// Returns how files are saved now: with the folder of the open solution, or without one when none is open. Files that are changed on the disk are read as
    /// everything else reads them now ([`SystemEncoding::detection`]). What is written with it counts as an agent's when an agent is behind what runs right now
    /// (MCPOPTIONS-061).
    pub fn now(app: &mut App) -> SolutionSaves {
        let saves = app.try_global::<Self>().map_or_default(|saves| saves.0.clone()).with_detection(SystemEncoding::detection(app));
        match CommandDispatcher::origin(app) {
            CommandOrigin::Agent(_) => saves.for_an_agent(Evaluations::gate(app)),
            CommandOrigin::User | CommandOrigin::Rustide => saves,
        }
    }

    /// Takes the solution at `solution_path` as the open one, or none.
    pub(crate) fn set_solution(app: &mut App, solution_path: Option<&Path>) {
        app.set_global(Self(solution_path.map_or_default(SolutionSaves::new)));
    }
}
