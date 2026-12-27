//! What an agent may read of a comparison and do in it: nothing unless the paths of both versions are in its folders (COMPARE-105). Which files those are is
//! decided by [`FileAccess`] alone.

use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Global, Task};
use rustide_commands::{CommandArguments, CommandOrigin};
use rustide_platform::{PathDestination, is_same_path};
use rustide_text::ComparedSide;
use rustide_user_interface::{AgentConnections, CommandDispatcher, FileAccess, MaybeStartingCommandHandler, StatusMessage};

use crate::{AgentOperations, ComparisonDocument, StepUnderWay};

/// The paths of both versions, the left one first, with where each was found to lead.
type FoundPaths = [(PathBuf, PathDestination); 2];

/// Finds the view that a command acts on now, if there is one.
pub(crate) type ViewFinder<View> = fn(&App) -> Option<Entity<View>>;

/// A view that shows texts of files, and in which a command of an agent does something only when a look at the disk says that they are open to it
/// ([`after_look`]).
pub(crate) trait LookedAt: Sized + 'static {
    /// What the status bar says when the command was for another view than the one that is shown once the look has ended.
    const REPLACED: &'static str;

    /// Looks up in the background where the paths lead now, for the command of the agent behind what runs. When a name alone says that a file is closed to it,
    /// the disk is asked nothing (MCPOPTIONS-062).
    fn look_for_command(&mut self, context: &Context<'_, Self>) -> Task<()>;

    /// Checks by what was found that whoever asks right now may use the files.
    ///
    /// # Errors
    ///
    /// Returns the sentence that the agent gets.
    fn check_open(&self, app: &App) -> Result<(), String>;
}

/// What a look at the disk is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LookPurpose {
    /// The comparison got other paths. Whoever reads the state first may do it by this look.
    NewPaths,
    /// An agent reads the state.
    Reading(CommandOrigin),
    /// An agent runs a command. No reading goes by this look.
    Command,
}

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
        self.keep_newest(number, found);
    }

    /// Keeps what the look `number` has `found` for commands, unless a newer one has ended before.
    fn keep_newest(&mut self, number: u64, found: FoundPaths) {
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
        let finding = self.look_up(LookPurpose::NewPaths, context);
        self.followed.looking = Some(finding);
    }

    /// Looks up where the paths of both versions lead now, for the reading of an agent that follows. The disk is asked nothing when a name alone says that the
    /// comparison is closed to the agent (MCPOPTIONS-062). Dropping the task gives the look up, and then the reading is withheld.
    pub(crate) fn look_for_reading(&mut self, context: &Context<'_, Self>) -> Task<()> {
        let reader = CommandDispatcher::origin(context);
        while self.followed.use_up(reader).is_some() {}
        self.look_unless_closed(LookPurpose::Reading(reader), context)
    }

    /// Checks that whoever asks right now may read the comparison and move in it: a person, or an agent that may use the files of both versions.
    ///
    /// # Errors
    ///
    /// Returns the sentence that the agent gets. While it is not known where a path leads, the file counts as outside.
    pub fn check_open_to_asker(&self, app: &App) -> Result<(), String> {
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

    /// Looks up where the paths lead now for the agent behind what runs, unless a name alone says that the comparison is closed to it: then the disk is asked
    /// nothing (MCPOPTIONS-062).
    fn look_unless_closed(&mut self, purpose: LookPurpose, context: &Context<'_, Self>) -> Task<()> {
        let access = FileAccess::now(context);
        let is_closed = self.paths(context).iter().any(|path| access.check(path, None).is_err());
        if is_closed { Task::ready(()) } else { self.look_up(purpose, context) }
    }

    /// Looks up where the paths lead now, and keeps that for `purpose`.
    fn look_up(&mut self, purpose: LookPurpose, context: &Context<'_, Self>) -> Task<()> {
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
                match purpose {
                    LookPurpose::NewPaths => this.followed.keep(number, found, None),
                    LookPurpose::Reading(reader) => this.followed.keep(number, found, Some(reader)),
                    LookPurpose::Command => this.followed.keep_newest(number, found),
                }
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
                if purpose == LookPurpose::NewPaths {
                    this.followed.looking = None;
                }
            });
            if let Err(error) = kept {
                tracing::debug!(%error, "a comparison closed before its paths were followed");
            }
        })
    }
}

impl LookedAt for ComparisonDocument {
    const REPLACED: &'static str = "Another comparison is shown by now, so nothing was done.";

    fn look_for_command(&mut self, context: &Context<'_, Self>) -> Task<()> {
        self.look_unless_closed(LookPurpose::Command, context)
    }

    fn check_open(&self, app: &App) -> Result<(), String> {
        self.check_open_to_asker(app)
    }
}

/// Returns the handler of a command that does `act` with the view that `find` finds, such as a comparison. For a person it does so at once. For an agent
/// `check` says first what is wrong with the arguments, then it is looked up in the background where the paths of the view lead now, and `act` follows only
/// when they are open to the agent and the view is still the one that the command acts on. Otherwise nothing changes and the status bar says why
/// (COMPARE-105). A command that finds no view acts at once, since `act` knows what to do without one.
///
/// What acts only later answers with the number of an operation, under which the agent reads how it ended ([`AgentOperations`]). So the commands are registered
/// with [`CommandDispatcher::register_maybe_starting`] and [`AGENT_OPERATION_NOTE`](crate::AGENT_OPERATION_NOTE).
pub(crate) fn after_look<View: LookedAt>(
    find: ViewFinder<View>,
    check: impl Fn(&CommandArguments, &App) -> Result<(), String> + 'static,
    act: impl Fn(&CommandArguments, &mut App) -> Result<(), String> + 'static,
) -> MaybeStartingCommandHandler {
    after_look_until_done(find, check, move |arguments, app| act(arguments, app).map(|()| None))
}

/// Does what [`after_look`] does for an `act` that can return something that is still under way. The operation of an agent goes on until that has ended, and
/// ends as it did.
pub(crate) fn after_look_until_done<View: LookedAt>(
    find: ViewFinder<View>,
    check: impl Fn(&CommandArguments, &App) -> Result<(), String> + 'static,
    act: impl Fn(&CommandArguments, &mut App) -> Result<Option<StepUnderWay>, String> + 'static,
) -> MaybeStartingCommandHandler {
    let act = Rc::new(act);
    Rc::new(move |arguments, app| {
        let Some(shown) = find(app).filter(|_| !FileAccess::now(app).is_unrestricted()) else {
            if let Some(under_way) = act(arguments, app)? {
                under_way.detach();
            }
            return Ok(None);
        };
        check(arguments, app)?;
        let origin = CommandDispatcher::origin(app);
        let operation = AgentOperations::start(app);
        let looking = shown.update(app, |view, context| view.look_for_command(context));
        let (known, wanted, work) = (shown.downgrade(), arguments.clone(), Rc::clone(&act));
        let acting = app.spawn(async move |task_app: &mut AsyncApp| {
            looking.await;
            let acted = task_app.update(|update_app| {
                // Also when MCP was switched off meanwhile, which ends every connection.
                if AgentConnections::has_ended(update_app, origin) {
                    return None;
                }
                Some(CommandDispatcher::run_for(update_app, origin, |origin_app| {
                    let still = known.upgrade().filter(|view| find(origin_app).is_some_and(|now| now == *view));
                    still
                        .ok_or_else(|| View::REPLACED.to_owned())
                        .and_then(|view| view.read(origin_app).check_open(origin_app))
                        .and_then(|()| work(&wanted, origin_app))
                }))
            });
            let done = match acted {
                None => return,
                Some(Ok(Some(under_way))) => under_way.await,
                Some(acted) => acted.map(|_| ()),
            };
            task_app.update(|update_app| {
                if AgentConnections::has_ended(update_app, origin) {
                    return;
                }
                CommandDispatcher::run_for(update_app, origin, |origin_app| {
                    if let Err(problem) = &done {
                        StatusMessage::set(origin_app, problem.clone());
                    }
                    AgentOperations::end(origin_app, operation, done);
                });
            });
        });
        // Each such command counts, so a later one does not take the place of this one.
        acting.detach();
        Ok(Some(operation))
    })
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
