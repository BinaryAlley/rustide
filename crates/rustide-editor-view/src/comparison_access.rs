//! What an agent may read of a comparison and do in it: nothing unless the paths of both versions are in its folders (COMPARE-105). Which files those are is
//! decided by [`FileAccess`] alone.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
};

use gpui::{App, AppContext as _, Context, Global, Task};
use rustide_platform::{PathDestination, is_same_path};
use rustide_user_interface::FileAccess;

use crate::ComparisonDocument;

/// Where the paths of both versions lead, the left one first. The user interface thread does not look at the disk, so this is found out in the background.
#[derive(Debug, Default)]
pub(crate) struct FollowedPaths {
    /// The paths with where each leads, once somebody has looked.
    found: Option<[(PathBuf, PathDestination); 2]>,
    /// Whether an agent may read the state by the last look. A link can lead elsewhere at any time, so each reading takes a look of its own.
    is_unused: Cell<bool>,
    /// The look that is under way.
    looking: Option<Task<()>>,
}

impl FollowedPaths {
    /// Returns whether `paths` are those that were looked up, or are being looked up.
    pub(crate) fn are_of(&self, paths: &[PathBuf; 2]) -> bool {
        self.looking.is_some() || self.found.as_ref().is_some_and(|found| found.iter().zip(paths).all(|((known, _), path)| is_same_path(known, path)))
    }

    /// Returns where `path`, that of the version number `index`, was found to lead.
    fn destination(&self, index: usize, path: &Path) -> Option<&PathDestination> {
        let (_, destination) = self.found.as_ref()?.get(index).filter(|(known, _)| is_same_path(known, path))?;
        Some(destination)
    }
}

/// The names under which comparisons were kept, each at its number.
#[derive(Default)]
struct KeptNames(Vec<String>);

impl Global for KeptNames {}

impl ComparisonDocument {
    /// Returns the paths of both versions, the left one first.
    pub(crate) fn paths(&self, app: &App) -> [PathBuf; 2] {
        [self.earlier_path.clone(), self.document().read(app).file_path().to_path_buf()]
    }

    /// Finds out in the background where the paths of both versions lead now. Until then what was found before for the same paths counts.
    pub(crate) fn follow_paths(&mut self, context: &mut Context<'_, Self>) {
        let finding = self.look_up(context);
        self.followed.looking = Some(finding);
    }

    /// Looks up where the paths of both versions lead now, for the reading of an agent that follows. The disk is asked nothing when a name alone says that the
    /// comparison is closed to the agent (MCPOPTIONS-062).
    pub(crate) fn look_for_reading(&self, context: &Context<'_, Self>) -> Task<()> {
        let access = FileAccess::now(context);
        let is_closed = self.paths(context).iter().any(|path| access.check(path, None).is_err());
        if is_closed { Task::ready(()) } else { self.look_up(context) }
    }

    /// Checks that whoever asks right now may read the comparison and move in it: a person, or an agent that may use the files of both versions.
    ///
    /// # Errors
    ///
    /// Returns the sentence that the agent gets. While it is not known where a path leads, the file counts as outside.
    pub(crate) fn check_open_to_asker(&self, app: &App) -> Result<(), String> {
        let access = FileAccess::now(app);
        if access.is_unrestricted() {
            return Ok(());
        }
        let paths = self.paths(app);
        paths.iter().enumerate().try_for_each(|(index, path)| access.check_told_file(path, self.followed.destination(index, path)))
    }

    /// Returns whether whoever reads the state right now is told the comparison. For an agent that uses up the look that was taken for it.
    pub(crate) fn is_told(&self, app: &App) -> bool {
        FileAccess::now(app).is_unrestricted() || (self.followed.is_unused.replace(false) && self.check_open_to_asker(app).is_ok())
    }

    /// Looks up where the paths lead now, and keeps that.
    fn look_up(&self, context: &Context<'_, Self>) -> Task<()> {
        let paths = self.paths(context);
        let finding = context.background_spawn(async move {
            paths.map(|path| {
                let destination = PathDestination::of(&path);
                (path, destination)
            })
        });
        context.spawn(async move |view, task_context| {
            let found = finding.await;
            let kept = view.update(task_context, |this, _| {
                this.followed.found = Some(found);
                this.followed.is_unused.set(true);
                this.followed.looking = None;
            });
            if let Err(error) = kept {
                tracing::debug!(%error, "a comparison closed before its paths were followed");
            }
        })
    }
}

/// Returns the number that stands for `name`, under which comparisons are kept: the same one each time.
pub(crate) fn number_of_name(name: &str, app: &mut App) -> usize {
    let KeptNames(names) = app.default_global();
    names.iter().position(|known| known == name).unwrap_or_else(|| {
        names.push(name.to_owned());
        names.len().saturating_sub(1)
    })
}
