//! The [`SolutionBuilds`] type.

use gpui::{App, AppContext as _, Entity, EventEmitter, Global};

/// The application's record of what features tell each other about builds.
struct MainSolutionBuilds(Entity<SolutionBuilds>);

impl Global for MainSolutionBuilds {}

/// What the feature that builds tells the other features about a build of the open solution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    },
}

/// What features tell each other about the builds of the open solution, so that none of them has to know which feature builds (AGENTS.md rule 57).
///
/// - **Following builds.** The feature that builds calls [`Self::report`] when a build starts and when it has ended. A feature that wants to hear of it
///   subscribes to the entity of [`Self::global`] and gets each [`SolutionBuildEvent`]. To start a build, a feature runs the command `build.build-solution`;
///   the operation that the command returns is the number of the build in the events. A build whose solution was closed meanwhile is not told of any more.
/// - **Holding builds off.** A feature that uses the files of a build, such as a run of tests, calls [`Self::hold`] with a name of its own and a sentence that
///   says why, and [`Self::release`] when it is done. The feature that builds starts no build while [`Self::held_for`] returns a sentence, shows that sentence
///   to whoever asks for a build, and draws its commands as disabled. It observes the entity to hear when that changes.
#[derive(Debug, Default)]
pub struct SolutionBuilds {
    /// Who holds builds off, each with the reason, in the order in which they began to.
    holds: Vec<(&'static str, &'static str)>,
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
        Self::global(app).update(app, |_, context| context.emit(event));
    }

    /// Holds builds off for `holder`, a name that a feature uses for nothing else, because of `reason`, a sentence for the user. A holder has one hold: holding
    /// again replaces its reason.
    pub fn hold(app: &mut App, holder: &'static str, reason: &'static str) {
        Self::global(app).update(app, |builds, context| {
            match builds.holds.iter_mut().find(|(holding, _)| *holding == holder) {
                Some(hold) => hold.1 = reason,
                None => builds.holds.push((holder, reason)),
            }
            context.notify();
        });
    }

    /// Ends the hold of `holder`, if it has one.
    pub fn release(app: &mut App, holder: &'static str) {
        Self::global(app).update(app, |builds, context| {
            let count = builds.holds.len();
            builds.holds.retain(|(holding, _)| *holding != holder);
            if builds.holds.len() != count {
                context.notify();
            }
        });
    }

    /// Returns why no build may start now: the reason of the feature that has held builds off the longest, or `None` when none does.
    pub fn held_for(app: &App) -> Option<&'static str> {
        let builds = app.try_global::<MainSolutionBuilds>()?.0.read(app);
        builds.holds.first().map(|(_, reason)| *reason)
    }
}
