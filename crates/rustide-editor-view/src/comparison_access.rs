//! What an agent may read of a comparison and do in it: nothing unless the paths of both versions are in its folders (COMPARE-105). Which files those are is
//! decided by [`FileAccess`] alone.

use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
};

use gpui::{App, AppContext as _, Context, Global, Task};
use rustide_commands::CommandOrigin;
use rustide_platform::{PathDestination, is_same_path};
use rustide_text::ComparedSide;
use rustide_user_interface::{CommandDispatcher, FileAccess};

use crate::ComparisonDocument;

/// The paths of both versions, the left one first, with where each was found to lead.
type FoundPaths = [(PathBuf, PathDestination); 2];

/// Where the paths of both versions lead. The user interface thread does not look at the disk, so this is found out in the background.
#[derive(Debug, Default)]
pub(crate) struct FollowedPaths {
    /// What the newest look found, once one has ended, with the number of that look.
    found: Option<(u64, FoundPaths)>,
    /// How many looks were started.
    look_count: u64,
    /// The looks by which an agent may still read the state, each for the one it was taken for, or for whoever comes first. A link can lead elsewhere at any
    /// time, so each reading uses up a look of its own.
    unused: RefCell<HashMap<Option<CommandOrigin>, FoundPaths>>,
    /// The look that is under way.
    looking: Option<Task<()>>,
}

impl FollowedPaths {
    /// Returns whether `paths` are those that were looked up, or are being looked up.
    pub(crate) fn are_of(&self, paths: &[PathBuf; 2]) -> bool {
        self.looking.is_some() || self.found.as_ref().is_some_and(|(_, found)| found.iter().zip(paths).all(|((known, _), path)| is_same_path(known, path)))
    }

    /// Notes that a look starts, and returns its number.
    fn begin_look(&mut self) -> u64 {
        self.look_count += 1;
        self.look_count
    }

    /// Keeps what the look `number` has `found` for a reading by `reader`, or by whoever comes first. Looks can end in another order than they were started,
    /// and an older one replaces nothing that a newer one found.
    fn keep(&mut self, number: u64, found: FoundPaths, reader: Option<CommandOrigin>) {
        self.unused.get_mut().insert(reader, found.clone());
        if self.found.as_ref().is_none_or(|(newest, _)| *newest < number) {
            self.found = Some((number, found));
        }
    }

    /// Takes the look by which `reader` may read the state now, if there is one.
    fn use_up(&self, reader: CommandOrigin) -> Option<FoundPaths> {
        let mut unused = self.unused.borrow_mut();
        unused.remove(&Some(reader)).or_else(|| unused.remove(&None))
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
        let finding = self.look_up(None, context);
        self.followed.looking = Some(finding);
    }

    /// Looks up where the paths of both versions lead now, for the reading of an agent that follows. The disk is asked nothing when a name alone says that the
    /// comparison is closed to the agent (MCPOPTIONS-062). Dropping the task gives the look up, and then the reading is withheld.
    pub(crate) fn look_for_reading(&mut self, context: &Context<'_, Self>) -> Task<()> {
        let reader = CommandDispatcher::origin(context);
        while self.followed.use_up(reader).is_some() {}
        let access = FileAccess::now(context);
        let is_closed = self.paths(context).iter().any(|path| access.check(path, None).is_err());
        if is_closed { Task::ready(()) } else { self.look_up(Some(reader), context) }
    }

    /// Checks that whoever asks right now may read the comparison and move in it: a person, or an agent that may use the files of both versions.
    ///
    /// # Errors
    ///
    /// Returns the sentence that the agent gets. While it is not known where a path leads, the file counts as outside.
    pub(crate) fn check_open_to_asker(&self, app: &App) -> Result<(), String> {
        self.check_look(self.followed.found.as_ref().map(|(_, found)| found), app)
    }

    /// Returns whether whoever reads the state right now is told the comparison. For an agent that uses up the look that was taken for it.
    pub(crate) fn is_told(&self, app: &App) -> bool {
        FileAccess::now(app).is_unrestricted() || {
            let look = self.followed.use_up(CommandDispatcher::origin(app));
            look.is_some() && self.check_look(look.as_ref(), app).is_ok()
        }
    }

    /// Checks by what `look` found that whoever asks right now may use the files of both versions.
    ///
    /// # Errors
    ///
    /// Returns the sentence that the agent gets. While it is not known where a path leads, the file counts as outside.
    fn check_look(&self, look: Option<&FoundPaths>, app: &App) -> Result<(), String> {
        let access = FileAccess::now(app);
        if access.is_unrestricted() {
            return Ok(());
        }
        self.paths(app).iter().enumerate().try_for_each(|(index, path)| access.check_told_file(path, look.and_then(|found| destination(found, index, path))))
    }

    /// Looks up where the paths lead now, and keeps that for a reading by `reader`, or by whoever comes first.
    fn look_up(&mut self, reader: Option<CommandOrigin>, context: &Context<'_, Self>) -> Task<()> {
        let paths = self.paths(context);
        let number = self.followed.begin_look();
        let finding = context.background_spawn(async move {
            paths.map(|path| {
                let destination = PathDestination::of(&path);
                (path, destination)
            })
        });
        context.spawn(async move |view, task_context| {
            let found = finding.await;
            let kept = view.update(task_context, |this, update_context| {
                this.followed.keep(number, found, reader);
                if let Some((_, [(_, left), (_, right)])) = this.followed.found.clone() {
                    // Whether an agent may copy from a version is asked there. A document knows by itself where its path leads.
                    for (side, destination) in [(ComparedSide::Left, left), (ComparedSide::Right, right)] {
                        this.editor(side).clone().update(update_context, |editor, _| {
                            if !editor.follows_document() {
                                editor.destination = Some(destination);
                            }
                        });
                    }
                }
                if reader.is_none() {
                    this.followed.looking = None;
                }
            });
            if let Err(error) = kept {
                tracing::debug!(%error, "a comparison closed before its paths were followed");
            }
        })
    }
}

/// Returns where `path`, that of the version number `index`, was `found` to lead.
fn destination<'found>(found: &'found FoundPaths, index: usize, path: &Path) -> Option<&'found PathDestination> {
    let (_, destination) = found.get(index).filter(|(known, _)| is_same_path(known, path))?;
    Some(destination)
}

/// Returns the number that stands for `name`, under which comparisons are kept: the same one each time.
pub(crate) fn number_of_name(name: &str, app: &mut App) -> usize {
    let KeptNames(names) = app.default_global();
    names.iter().position(|known| known == name).unwrap_or_else(|| {
        names.push(name.to_owned());
        names.len().saturating_sub(1)
    })
}

#[cfg(test)]
#[path = "../tests/unit/comparison_access.rs"]
mod tests;
