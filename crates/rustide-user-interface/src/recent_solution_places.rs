//! The [`RecentSolutionPlaces`] type.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use gpui::{App, AppContext as _, AsyncApp, BorrowAppContext as _, Global, Task};
use rustide_platform::PathDestination;

use crate::{FileAccess, TextByReader};

/// Where the paths of the recent solutions lead, which decides whether an agent is told of one (RECENTSLN-013). The disk is asked in the background
/// soon after a solution comes to the list, so that reading a state never waits for it. Until the answer is there, no agent is told of the solution.
///
/// This is apart from [`crate::RecentSolutions`], so that whoever observes the list does not hear of each answer.
#[derive(Debug, Default)]
pub(crate) struct RecentSolutionPlaces {
    /// Where each path leads, as far as somebody has looked.
    destinations: HashMap<PathBuf, PathDestination>,
    /// What looks for the others.
    looking: Option<Task<()>>,
}

impl Global for RecentSolutionPlaces {}

impl RecentSolutionPlaces {
    /// Finds out in the background where those of `paths` lead of which nobody knows, one after the other, and forgets those that are not among them.
    pub(crate) fn follow(app: &mut App, paths: &[PathBuf]) {
        let places = app.default_global::<Self>();
        let listed: HashSet<&PathBuf> = paths.iter().collect();
        places.destinations.retain(|path, _| listed.contains(path));
        let unknown: Vec<PathBuf> = paths.iter().filter(|path| !places.destinations.contains_key(*path)).cloned().collect();
        if unknown.is_empty() {
            return;
        }
        let looking = app.spawn(async move |task_app: &mut AsyncApp| {
            for path in unknown {
                let followed = path.clone();
                let destination = task_app.background_spawn(async move { PathDestination::of(&followed) }).await;
                task_app.update(|found_app| found_app.update_global::<Self, _>(|this, _| this.destinations.insert(path, destination)));
            }
        });
        app.default_global::<Self>().looking = Some(looking);
    }

    /// Forgets where `path` leads, so that the next [`Self::follow`] looks again: its links can have changed since it was opened last.
    pub(crate) fn forget(app: &mut App, path: &Path) {
        app.default_global::<Self>().destinations.remove(path);
    }

    /// Returns whether whoever has `access` is told of the solution at `path`.
    pub(crate) fn is_told(app: &App, path: &Path, access: &FileAccess) -> bool {
        access.is_unrestricted() || Self::destination(app, path).is_some_and(|destination| access.check_destination(destination).is_ok())
    }

    /// Returns `text`, which can name the solution at `path`, with `other` in its place for an agent that is not told of it. What counts for a solution that is
    /// on no list is its name.
    pub(crate) fn text_about(app: &App, path: &Path, text: impl Into<String>, other: impl Into<String>) -> TextByReader {
        let told = TextByReader::new(text);
        match Self::destination(app, path) {
            Some(destination) => told.or_without_place(destination.clone(), other),
            None => told.or_without(vec![path.to_path_buf()], other),
        }
    }

    /// Returns where `path` leads, if somebody has found that out.
    fn destination<'app>(app: &'app App, path: &Path) -> Option<&'app PathDestination> {
        app.try_global::<Self>()?.destinations.get(path)
    }
}
