//! The [`SolutionState`] type: the extension point through which features remember things about the open solution.

use std::path::{Path, PathBuf};

use gpui::{App, Global};
use rustide_commands::CommandOrigin;
use rustide_workspace::SolutionStateFolder;

use crate::{Evaluations, settings_registry::close_to_agents};

/// What Rustide remembers about the open solution, in the hidden folder `.rt` beside it (specs/shell/solution-folder-state.md, ADR 0007).
///
/// This is the extension point for a feature that remembers something for one solution. A choice that holds for all solutions is a [`crate::Setting`]. Its
/// contract:
///
/// - The feature takes the folder with [`SolutionState::folder`] on the user interface thread, while the solution is open that it is about, and lets it go
///   along to the background thread that reads or writes. The folder stays that of the same solution, also when another one is opened meanwhile.
/// - It chooses the names of its files and their content, which begins with its kind and the number of its format, and decides when to write. A file is
///   replaced as a whole, and the last one to write counts.
/// - What it reads was written by a Rustide of this user on this computer. Otherwise it is not there. The user can delete the folder at any time, so whoever
///   finds nothing starts afresh and says nothing.
/// - When there is no folder or it cannot be written, nothing is remembered. The log says so, and nobody tells the user (SOLSTATE-007).
/// - Agents reach neither the folder nor the key that marks the files, whatever permissions they have (SOLSTATE-006).
#[derive(Debug)]
pub struct SolutionState {
    /// The folder of the key, or `None` when nothing is remembered.
    key_folder: Option<PathBuf>,
    /// The folder of the open solution, if one is open and things are remembered.
    folder: Option<SolutionStateFolder>,
    /// Whether an agent opened that solution.
    is_opened_by_agent: bool,
}

impl Global for SolutionState {}

impl SolutionState {
    /// Begins to remember, with the key in `key_folder`, which the application gets from `rustide_platform::local_state_folder()`. Without a folder, and when
    /// this is never called, nothing is remembered. The application calls it once, before a solution is opened. The folder of the key is closed to agents
    /// from then on; every folder named `.rt` always is. What agents write is noted there too, for [`Evaluations`] (MCPOPTIONS-067).
    pub fn start(app: &mut App, key_folder: Option<PathBuf>) {
        if let Some(folder) = &key_folder {
            close_to_agents(app, folder);
        } else {
            tracing::warn!("no folder for what belongs to this computer is known, so nothing is remembered about solutions");
        }
        Evaluations::gate(app).keep_notes(key_folder.as_deref());
        app.set_global(Self { key_folder, folder: None, is_opened_by_agent: false });
    }

    /// Returns the folder for what belongs to this computer, which holds the key, or `None` when it is not known.
    pub(crate) fn key_folder(app: &App) -> Option<PathBuf> {
        app.try_global::<Self>()?.key_folder.clone()
    }

    /// Returns the folder of the open solution, or `None` when there is no solution or nothing is remembered.
    pub fn folder(app: &App) -> Option<SolutionStateFolder> {
        app.try_global::<Self>()?.folder.clone()
    }

    /// Returns whether an agent opened the solution of [`SolutionState::folder`]. What a feature shows of it to a person starts afresh then, and nothing about
    /// that is written (SOLSTATE-019, SOLSTATE-040).
    pub fn is_opened_by_agent(app: &App) -> bool {
        app.try_global::<Self>().is_some_and(|state| state.is_opened_by_agent)
    }

    /// Takes the solution at `solution_path`, which `opener` has opened, as the open one, or none.
    pub(crate) fn set_solution(app: &mut App, solution_path: Option<&Path>, opener: CommandOrigin) {
        Evaluations::gate(app).set_solution(solution_path);
        let Some(key_folder) = app.try_global::<Self>().and_then(|state| state.key_folder.clone()) else { return };
        let folder = solution_path.map(|path| SolutionStateFolder::new(path, &key_folder));
        app.set_global(Self { key_folder: Some(key_folder), folder, is_opened_by_agent: matches!(opener, CommandOrigin::Agent(_)) });
    }
}
