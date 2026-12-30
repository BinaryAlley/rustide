//! The [`SolutionBuilds`] type.

use std::{mem, path::PathBuf, sync::Arc, time::SystemTime};

use gpui::{App, AppContext as _, Entity, EventEmitter, Global};
use rustide_commands::CommandOrigin;

use crate::FileSentences;

/// The application's record of what features tell each other about builds.
struct MainSolutionBuilds(Entity<SolutionBuilds>);

impl Global for MainSolutionBuilds {}

/// What the feature that builds tells the other features about a build of the open solution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SolutionBuildEvent {
    /// A build was started. From now on it may replace the files that the projects build.
    Started {
        /// The number of the build: the operation that the command which started it returned.
        number: u64,
    },
    /// A build has ended, in whatever way, and nothing of it runs any more.
    Ended {
        /// The number of the build.
        number: u64,
        /// Whether everything was built: no project failed, and the build was neither cancelled nor kept from beginning.
        has_succeeded: bool,
        /// The files of the projects that the build built again, in no order: those that it started and built with success, also when it failed on
        /// another project or was cancelled later. A project that it left as up to date, skipped or failed on is not among them. A feature that builds
        /// and cannot tell which projects it left as they were names every project that the build covered. A path may be spelled in another way than
        /// another feature spells it, so it is compared as `rustide_platform::is_same_path` does.
        rebuilt_project_paths: Arc<[PathBuf]>,
    },
}

/// What features tell each other about the builds of the open solution, so that none of them has to know which feature builds (AGENTS.md rule 57).
///
/// - **Following builds.** The feature that builds calls [`Self::report`] when a build starts and when it has ended. A feature that wants to hear of it
///   subscribes to the entity of [`Self::global`] and gets each [`SolutionBuildEvent`]. To start a build, a feature runs the command `build.build-solution`;
///   the operation that the command returns is the number of the build in the events. A build whose solution was closed meanwhile is not told of any more.
/// - **What a build replaced.** With the end of a build the feature that builds names the projects that the build built again. A feature that keeps something
///   made from the built files of a project, such as the results of its tests, takes it for older than those files from then on. A build that names no project
///   has replaced nothing.
/// - **Holding builds off.** A feature that uses the files of a build, such as a run of tests, calls [`Self::hold`] with a name of its own and a sentence that
///   says why, and [`Self::release`] when it is done. The feature that builds starts no build while [`Self::held_for`] returns a sentence, shows that sentence
///   to whoever asks for a build, and draws its commands as disabled. It observes the entity to hear when that changes.
/// - **Waiting for a build.** A feature that must not change the solution while it is built, such as one that adds a project, asks [`Self::is_running`]. It
///   observes the entity to hear when that changes.
/// - **A build as a step.** A feature that builds as one step of its own work, such as a run of tests, runs the command inside [`Self::as_step`]. The feature
///   that builds looks at [`Self::is_step`] in the moment in which its command runs. Such a build shows no window when it starts, because the user waits for
///   something else. When it fails, that work is over, so the errors come to the front with the focus for a user, and without it for an agent (TESTEXP-032).
/// - **On whose behalf a build goes on.** An agent can answer a question that Rustide asks during the build of a person, and then the build goes on for that
///   agent. The feature that builds says so with [`Self::go_on_for`], for every build, before it asks for the clearance of the build. A feature that starts
///   programs after a build asks [`Self::origin_of`] and goes on for that one, so that the answer never lends an agent the rights of a person (BUILD-074).
/// - **A build that did not start.** When a file could not be saved, the feature that builds says why with [`Self::note_not_started`] before it reports the end
///   of that build. A feature for which the build was a step shows that with [`Self::reason_not_started`], which tells each reader only of the files that they
///   may use (FILECMD-053).
///
/// Work that is over in a moment and that a build must not come between, such as putting back files that an earlier run of tests has changed, calls
/// [`Self::delay`] in place of [`Self::hold`], and [`Self::end_delay`] when it is done. A build can be started meanwhile and can be cancelled, but the feature
/// that builds does not let it touch a file while [`Self::delayed_for`] returns a sentence, which it shows, and lets it go on by itself afterwards.
#[derive(Debug, Default)]
pub struct SolutionBuilds {
    /// Whether a build that is started now is a step of something else.
    is_step: bool,
    /// The number of the build that runs, while one does.
    running: Option<u64>,
    /// The build that was the last one to go on after its files were saved, and on whose behalf it did.
    origin: Option<(u64, CommandOrigin)>,
    /// When that build went on.
    went_on_at: Option<SystemTime>,
    /// The last build that did not start, and why.
    not_started: Option<(u64, FileSentences)>,
    /// Who holds builds off, each with the reason, in the order in which they began to.
    holds: Vec<(&'static str, &'static str)>,
    /// Whom builds wait for, each with the reason, in the order in which they began.
    delays: Vec<(&'static str, &'static str)>,
}

impl EventEmitter<SolutionBuildEvent> for SolutionBuilds {}

impl SolutionBuilds {
    /// Returns the record of `app`, which is created when there is none yet.
    pub fn global(app: &mut App) -> Entity<Self> {
        if let Some(main) = app.try_global::<MainSolutionBuilds>() {
            return main.0.clone();
        }
        let builds = app.new(|_| Self::default());
        app.set_global(MainSolutionBuilds(builds.clone()));
        builds
    }

    /// Tells whoever subscribed what happened to a build. Only the feature that builds calls this.
    pub fn report(app: &mut App, event: SolutionBuildEvent) {
        Self::global(app).update(app, |builds, context| {
            match event {
                SolutionBuildEvent::Started { number } => builds.running = Some(number),
                SolutionBuildEvent::Ended { number, .. } if builds.running == Some(number) => builds.running = None,
                SolutionBuildEvent::Ended { .. } => {}
            }
            context.notify();
            context.emit(event);
        });
    }

    /// Notes that the build `number` goes on for `origin` once its files are saved: for whoever started it, or for the agent that answered a question about
    /// them. Only the feature that builds calls this.
    pub fn go_on_for(app: &mut App, number: u64, origin: CommandOrigin) {
        Self::global(app).update(app, |builds, _| {
            builds.origin = Some((number, origin));
            builds.went_on_at = Some(SystemTime::now());
        });
    }

    /// Returns when the build `number` went on once its files were saved, or `None` when nobody has said so, or when a later build has gone on since. A source
    /// file that was written later is perhaps not the one that was built.
    pub fn went_on_at(app: &App, number: u64) -> Option<SystemTime> {
        let builds = app.try_global::<MainSolutionBuilds>()?.0.read(app);
        builds.went_on_at.filter(|_| builds.origin.is_some_and(|(known, _)| known == number))
    }

    /// Returns on whose behalf the build `number` goes on, or `None` when nobody has said so, or when a later build has gone on since.
    pub fn origin_of(app: &App, number: u64) -> Option<CommandOrigin> {
        let (known, origin) = app.try_global::<MainSolutionBuilds>()?.0.read(app).origin?;
        (known == number).then_some(origin)
    }

    /// Notes that the build `number` does not start because of `reason`, which says which files could not be saved. Only the feature that builds calls this.
    pub fn note_not_started(app: &mut App, number: u64, reason: FileSentences) {
        Self::global(app).update(app, |builds, _| builds.not_started = Some((number, reason)));
    }

    /// Returns why the build `number` did not start, or `None` when nobody has said so, or when a later build did not start either.
    pub fn reason_not_started(app: &App, number: u64) -> Option<FileSentences> {
        let (known, reason) = app.try_global::<MainSolutionBuilds>()?.0.read(app).not_started.as_ref()?;
        (*known == number).then(|| reason.clone())
    }

    /// Returns whether a build of the open solution runs now.
    pub fn is_running(app: &App) -> bool {
        app.try_global::<MainSolutionBuilds>().is_some_and(|main| main.0.read(app).running.is_some())
    }

    /// Takes the build that runs as over, because its solution was closed and nobody tells its end.
    pub(crate) fn forget_running(app: &mut App) {
        Self::global(app).update(app, |builds, context| {
            if builds.running.take().is_some() {
                context.notify();
            }
        });
    }

    /// Holds builds off for `holder`, a name that a feature uses for nothing else, because of `reason`, a sentence for the user. A holder has one hold: holding
    /// again replaces its reason.
    pub fn hold(app: &mut App, holder: &'static str, reason: &'static str) {
        Self::global(app).update(app, |builds, context| {
            put(&mut builds.holds, holder, reason);
            context.notify();
        });
    }

    /// Ends the hold of `holder`, if it has one.
    pub fn release(app: &mut App, holder: &'static str) {
        Self::global(app).update(app, |builds, context| {
            if take_out(&mut builds.holds, holder) {
                context.notify();
            }
        });
    }

    /// Lets builds wait for `holder`, a name that a feature uses for nothing else, because of `reason`, a sentence for the user. A holder has one delay:
    /// another one replaces its reason.
    pub fn delay(app: &mut App, holder: &'static str, reason: &'static str) {
        Self::global(app).update(app, |builds, context| {
            put(&mut builds.delays, holder, reason);
            context.notify();
        });
    }

    /// Ends the delay of `holder`, if it has one, so that a build which waits goes on when nobody else has one.
    pub fn end_delay(app: &mut App, holder: &'static str) {
        Self::global(app).update(app, |builds, context| {
            if take_out(&mut builds.delays, holder) {
                context.notify();
            }
        });
    }

    /// Returns why a build that is started now waits: the reason of the feature that builds have waited for the longest, or `None` when they need not wait.
    pub fn delayed_for(app: &App) -> Option<&'static str> {
        let builds = app.try_global::<MainSolutionBuilds>()?.0.read(app);
        builds.delays.first().map(|(_, reason)| *reason)
    }

    /// Does `work`, which starts a build as one step of something else, and returns what it returns. A build that is started later, when `work` has returned,
    /// is none of its steps.
    pub fn as_step<T>(app: &mut App, work: impl FnOnce(&mut App) -> T) -> T {
        let builds = Self::global(app);
        let was_step = builds.update(app, |marked, _| mem::replace(&mut marked.is_step, true));
        let result = work(app);
        builds.update(app, |marked, _| marked.is_step = was_step);
        result
    }

    /// Returns whether a build that is started now is a step of something else ([`Self::as_step`]).
    pub fn is_step(app: &App) -> bool {
        app.try_global::<MainSolutionBuilds>().is_some_and(|main| main.0.read(app).is_step)
    }

    /// Returns why no build may start now: the reason of the feature that has held builds off the longest, or `None` when none does.
    pub fn held_for(app: &App) -> Option<&'static str> {
        let builds = app.try_global::<MainSolutionBuilds>()?.0.read(app);
        builds.holds.first().map(|(_, reason)| *reason)
    }
}

/// Puts `holder` with its `reason` at the end of `holders`, or gives it the new reason when it is there already.
fn put(holders: &mut Vec<(&'static str, &'static str)>, holder: &'static str, reason: &'static str) {
    match holders.iter_mut().find(|(holding, _)| *holding == holder) {
        Some(held) => held.1 = reason,
        None => holders.push((holder, reason)),
    }
}

/// Takes `holder` out of `holders`, and returns whether it was there.
fn take_out(holders: &mut Vec<(&'static str, &'static str)>, holder: &'static str) -> bool {
    let count = holders.len();
    holders.retain(|(holding, _)| *holding != holder);
    holders.len() != count
}
