//! The [`TestRuns`], [`TestRunParticipant`], [`TestRunPlan`], [`TestedProject`], [`TestRunEnd`] and [`TestRunEnding`] types.

use std::{fmt, path::PathBuf, rc::Rc, time::Duration};

use gpui::{App, Global, Task};
use rustide_host_protocol::{TestCollector, TestsCollectedNotification};

/// The application's record of the features that take part in runs of tests.
#[derive(Default)]
struct MainTestRuns(Vec<TestRunParticipant>);

impl Global for MainTestRuns {}

/// A run of tests whose build is over and whose test process has not started yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestRunPlan {
    /// The number of the run: the operation that the command which started it returned. No other run of this session has it.
    pub number: u64,
    /// The number of the build that made what is tested, as [`crate::SolutionBuildEvent`] tells it, or `None` when nothing was built for the run.
    pub build_number: Option<u64>,
    /// The projects whose tests run, each with the framework, or `None` for all tests of the solution.
    pub projects: Option<Vec<TestedProject>>,
    /// How many tests were chosen, or `None` for all tests of the solution: how many those are is known only when they are found.
    pub test_count: Option<usize>,
}

/// A project of which a run runs tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestedProject {
    /// The path of the project file.
    pub path: PathBuf,
    /// The target framework, or `None` for all of the project.
    pub target_framework: Option<String>,
}

/// A run of tests that is over: nothing that it started runs any more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestRunEnd {
    /// The number of the run.
    pub number: u64,
    /// How it ended.
    pub ending: TestRunEnding,
    /// How many tests have a result.
    pub test_count: usize,
    /// How many of those failed.
    pub failed_count: usize,
    /// What each collector left for each project and framework, those of other features among them. It is complete only when the run was completed.
    pub collected: Vec<TestsCollectedNotification>,
}

/// How a run of tests ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestRunEnding {
    /// The tests ran to the end.
    Completed,
    /// Somebody cancelled the run.
    Cancelled,
    /// The tests could not be run, or their process stopped by itself.
    BrokenOff,
    /// The solution was closed during the run.
    SolutionClosed,
}

/// Returns, for a run, the collectors that take part in it for the feature. There can be none.
pub type PrepareTestRun = Rc<dyn Fn(&TestRunPlan, &mut App) -> Task<Vec<TestCollector>>>;

/// Does what the feature has to do when a run is over.
pub type FinishTestRun = Rc<dyn Fn(TestRunEnd, &mut App) -> Task<()>>;

/// A feature that takes part in runs of tests ([`TestRuns`]).
#[derive(Clone)]
pub struct TestRunParticipant {
    /// What the feature is called where the output of the tests names it, as at the beginning of a sentence.
    pub name: &'static str,
    /// Is called for each run before its test process starts.
    pub prepare: PrepareTestRun,
    /// Is called once for each run that `prepare` was called for.
    pub finish: FinishTestRun,
}

impl fmt::Debug for TestRunParticipant {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("TestRunParticipant").field("name", &self.name).finish_non_exhaustive()
    }
}

/// Lets features take part in the runs of tests, so that the feature that runs tests knows none of them (AGENTS.md rule 57, TESTEXP-100).
///
/// - **Taking part.** A feature registers a [`TestRunParticipant`] with [`Self::register`] when the application starts.
/// - **Before the tests.** When the build of a run is over and it is known which tests run, [`TestRunParticipant::prepare`] is called on the user interface
///   thread, so it only starts work. What its task returns takes part in the run through the test platform, and no file of a project is changed for it. The
///   feature has [`Self::PREPARE_LIMIT`]; after that its task is dropped and the run goes on without it. A run that has no test, or whose build failed, does
///   not call it.
/// - **After the tests.** When every process of the run has ended, [`TestRunParticipant::finish`] is called, once for each call of `prepare`, however the run
///   ended. Only when its task is done, or after [`Self::FINISH_LIMIT`], does the run count as ended, and only then can another run or a build start: so the
///   feature puts back in that task what it changed in the built files. A task that takes longer goes on, but nothing waits for it any more.
/// - **When Rustide exits** the processes of a run are ended and `finish` is not called. What must happen then belongs into [`crate::register_exit_work`].
#[derive(Debug)]
pub struct TestRuns;

impl TestRuns {
    /// How long a run waits for a feature when it is over.
    pub const FINISH_LIMIT: Duration = Duration::from_secs(30);
    /// How long a feature has to prepare for a run.
    pub const PREPARE_LIMIT: Duration = Duration::from_secs(5);

    /// Has `participant` take part in every run from now on.
    pub fn register(app: &mut App, participant: TestRunParticipant) {
        app.default_global::<MainTestRuns>().0.push(participant);
    }

    /// Tells every feature that takes part of the run `plan`, and returns their names, each with the task that says what it adds. Only the feature that runs
    /// tests calls this.
    pub fn prepare(app: &mut App, plan: &TestRunPlan) -> Vec<(&'static str, Task<Vec<TestCollector>>)> {
        let participants = Self::participants(app);
        participants.into_iter().map(|participant| (participant.name, (participant.prepare)(plan, app))).collect()
    }

    /// Tells every feature that takes part how a run that [`Self::prepare`] was called for ended, and returns their names, each with the task that ends when
    /// it is done. Only the feature that runs tests calls this.
    pub fn finish(app: &mut App, end: &TestRunEnd) -> Vec<(&'static str, Task<()>)> {
        let participants = Self::participants(app);
        participants.into_iter().map(|participant| (participant.name, (participant.finish)(end.clone(), app))).collect()
    }

    /// Returns the features that take part.
    fn participants(app: &App) -> Vec<TestRunParticipant> {
        app.try_global::<MainTestRuns>().map(|runs| runs.0.clone()).unwrap_or_default()
    }
}
