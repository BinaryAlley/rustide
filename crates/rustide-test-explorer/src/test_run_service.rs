//! The [`TestRunService`] and [`RunProgress`] types.

use std::{
    collections::HashSet,
    iter, mem,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use async_channel::Receiver;
use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Subscription, Task, WeakEntity};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::{
    DiscoverTestsRequest, RequestId, RunTestsRequest, RunTestsResponse, TestCollector, TestProjectSelection, TestRequestOutcome, TestResultsNotification,
    TestsCollectedNotification, TestsDiscoveredNotification,
};
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, Evaluations, ExitWork, OutputService, RegistrationError, SolutionBuildEvent, SolutionBuilds, SolutionService,
    StateRegistry, StatusMessage, TestRunEnd, TestRunEnding, TestRunPlan, TestedProject, drop_in_background, register_exit_work,
};
use rustide_workspace::{
    EvaluationClearance, EvaluationWork, OutputEntry, OutputLimits, OutputLineKind, OutputText, ProjectKind, ProjectState, SolutionSession,
};
use serde_json::{Value, json};

use crate::{
    TestExplorerOptions, TestExplorerService, TestState,
    ended_run::{EndedRun, RunEnding},
    run_participants::{Answers, ask_participants, tell_participants},
    run_selection::{ChosenTests, RunScope, RunSelection},
    run_tally::RunTally,
    searched_projects::SearchedProjects,
    started_hosts::StartedHosts,
    test_box::TestBoxService,
    test_commands::{
        BOX_RUN, BOX_RUN_ALL, CANCEL, REPEAT_LAST_RUN, RUN, RUN_AT_CARET, RUN_FAILED, RUN_NOT_RUN, RUN_PASSED, RUNNING, SHOW_OUTPUT, show_output_window,
    },
    test_explorer_service::ModelChange,
    test_host_run::{EndOnDrop, TestHostEnding, TestHostEvent, TestHostOutput, TestHostRequest, TestHostRun},
    test_model::TestModel,
    test_place::{CaretPlace, TestPlace},
};

/// The name of the output that finding and running tests write to (TESTEXP-037).
const OUTPUT_NAME: &str = "Tests";

/// The state of the run.
const RUN_STATE: &str = "test-explorer.run";

/// What the status line says while nothing was found or run yet (TESTEXP-004).
const READY: &str = "Ready";

/// The name under which this feature holds builds off while tests use the built files (TESTEXP-035).
const HOLDER: &str = "tests";

/// What somebody who asks for a build is told while tests use the built files.
const HOLD_REASON: &str = "Tests are running. A build would replace the files that they run from.";

/// How long Rustide waits for hosts of tests when it exits. They are ended by force at once, which takes the operating system a moment (TESTEXP-039).
const EXIT_PATIENCE: Duration = Duration::from_secs(5);

/// The number of the one request that each process gets.
const REQUEST_ID: RequestId = RequestId::new(1);

/// The command that builds the solution, which the feature that builds registers.
const BUILD_SOLUTION: CommandId = CommandId::new("build.build-solution");

/// The command that cancels the build that runs.
const CANCEL_BUILD: CommandId = CommandId::new("build.cancel");

/// The solution file with the configuration and the platform that a host is asked about.
type SolutionTarget = (String, Option<String>, Option<String>);

/// What picks the tests of a run out of all tests, where the tests are asked: on a background thread.
type TestSelector = Box<dyn FnOnce(&mut TestModel) -> RunSelection + Send>;

/// Returns the files of the projects of `session` that are not unloaded, as a request about tests names them, or `None` when none is unloaded, so that all of
/// them are meant (SECTX-058). A container project is never named, because it has no tests (SETREE-047).
fn loaded_beside_unloaded(session: &SolutionSession) -> Option<Vec<String>> {
    let mut projects = session.solution().project_paths();
    let has_unloaded = projects.iter().any(|project| session.is_unloaded(project));
    projects.retain(|project| !session.is_unloaded(project) && !ProjectKind::is_container_project(project));
    has_unloaded.then(|| projects.iter().map(|project| project.to_string_lossy().into_owned()).collect())
}

/// Returns what names all tests of the project whose file is at `project_path`.
const fn all_tests_of(project_path: String) -> TestProjectSelection {
    TestProjectSelection { project_path, target_framework: None, test_identifiers: None }
}

/// What a run, or finding tests, is doing (TESTEXP-112).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunPhase {
    /// The build before the run goes on.
    Building,
    /// A host finds tests.
    Finding,
    /// A host runs tests.
    Running,
}

impl RunPhase {
    /// Returns the name of the phase in the state that agents read.
    const fn name(self) -> &'static str {
        match self {
            Self::Building => "building",
            Self::Finding => "finding",
            Self::Running => "running",
        }
    }
}

/// How far what goes on is, for the progress line of the status line (TESTEXP-005).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum RunProgress {
    /// Nobody knows how far: the build goes on, or tests are being found.
    Unknown,
    /// This share of the tests of the run has finished, from 0 to 1.
    Share(f32),
}

impl RunProgress {
    /// Returns how the progress line shows this, for the state of the window.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Unknown => "moving",
            Self::Share(_) => "growing",
        }
    }
}

/// A run, or finding tests by itself, that goes on.
#[derive(Debug)]
struct ActiveWork {
    /// What tells this work from all others, so that nothing a process of earlier work says is taken for it.
    serial: u64,
    /// The number of the run, or `None` when tests are only found.
    run_number: Option<u64>,
    /// Who is behind it.
    origin: CommandOrigin,
    /// What it is doing.
    phase: RunPhase,
    /// The number of the build that the run waits for.
    build_number: Option<u64>,
    /// Receives the tests that the run covers, until they are known.
    asked: Option<Receiver<ChosenTests>>,
    /// The tests that the run covers.
    selection: Option<Arc<RunSelection>>,
    /// The projects that the host of the run searches for tests before it runs some.
    searched: Option<SearchedProjects>,
    /// The process. Dropping it ends the process.
    host: Option<EndOnDrop>,
    /// Takes over what the process says.
    following: Option<Task<()>>,
    /// Ends the process by force when it was asked to stop and has not said in time that it has (TESTEXP-039).
    limit: Option<Task<()>>,
    /// Whether it was cancelled.
    is_cancelling: bool,
    /// How many tests the host said it runs.
    test_count: Option<u32>,
    /// When the host was started.
    hosting_started: Option<Instant>,
    /// How the run ended, while the rows of the list do not show that yet, or while features that take part in it are not done.
    ending: Option<RunEnding>,
    /// Whether features take part in the run and were not told yet how it ended (TESTEXP-100).
    is_shared: bool,
    /// Waits for the features that were told how the run ended.
    finishing: Option<Task<()>>,
    /// What the collectors of those features left.
    collected: Vec<TestsCollectedNotification>,
}

impl ActiveWork {
    /// Creates the work `serial` for `origin`, which begins with `phase`: the run `run_number`, or finding tests.
    const fn new(serial: u64, run_number: Option<u64>, origin: CommandOrigin, phase: RunPhase) -> Self {
        Self {
            serial,
            run_number,
            origin,
            phase,
            build_number: None,
            asked: None,
            selection: None,
            searched: None,
            host: None,
            following: None,
            limit: None,
            is_cancelling: false,
            test_count: None,
            hosting_started: None,
            ending: None,
            is_shared: false,
            finishing: None,
            collected: Vec::new(),
        }
    }
}

/// Finds and runs the tests of the open solution, each time in a host process of its own (TESTEXP-038), and hands what the hosts say to the
/// [`TestExplorerService`]. One run goes on at a time (TESTEXP-035).
///
/// A run builds the solution first, with the command of whatever feature builds, and follows that build through [`SolutionBuilds`]; while its tests use the
/// built files it holds builds off there. Tests are found by itself after a person opened a solution and after each build (TESTEXP-010, TESTEXP-114).
/// Nothing here waits for a process, and nothing here goes through tests or results, of which there can be a hundred thousand: what a host has said meanwhile
/// is taken over together, each change of the tests is made off the user interface thread, and so are the lists of tests that are asked for.
#[derive(Debug)]
pub(crate) struct TestRunService {
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The tests.
    tests: Entity<TestExplorerService>,
    /// How tests are found and run.
    options: TestExplorerOptions,
    /// The output named "Tests", from the moment when tests are first looked for or run. Until then nothing was written to it, and its name is not taken
    /// (TESTEXP-037).
    output: Option<OutputText>,
    /// The file of the open solution, as far as this service has taken note of it.
    solution_path: Option<PathBuf>,
    /// Whether it was decided, once the open solution had loaded, whether its tests are looked for.
    has_looked: bool,
    /// The projects of the open solution that are unloaded, as far as this service has taken note of them (SECTX-058).
    unloaded: HashSet<PathBuf>,
    /// The projects that were loaded again and whose tests are looked for as soon as they are read.
    loaded_again: Vec<PathBuf>,
    /// The serial of the last work.
    last_serial: u64,
    /// The number of the last run.
    last_number: u64,
    /// What goes on.
    active: Option<ActiveWork>,
    /// Every process that may still be there.
    started_hosts: StartedHosts,
    /// The processes that were given up and may still write their last text to the output.
    retired: Vec<Arc<TestHostRun>>,
    /// The last run that ended.
    last: Option<EndedRun>,
    /// The tests of the last run, for Repeat Last Run.
    last_selection: Option<Arc<RunSelection>>,
    /// The projects that builds have built again since their tests were last found (TESTEXP-010).
    rebuilt: HashSet<PathBuf>,
    /// Why the tests could not be looked for the last time, until something else begins.
    finding_problem: Option<String>,
    /// How many warnings the host of the last or current work wrote (TESTEXP-004).
    warning_count: usize,
    /// How many errors it wrote.
    error_count: usize,
    /// The subscriptions to the solution, the builds, the tests and the end of Rustide.
    _subscriptions: Vec<Subscription>,
}

impl TestRunService {
    /// Adds what finds and runs the tests of `solution` to `app`, as `options` say: the commands that run tests and the one that cancels, and the state
    /// `test-explorer.run`. The tests go to `tests`. The output "Tests" is added when tests are first looked for or run.
    /// Rustide waits for a moment when it exits, until no process of tests is there any more.
    ///
    /// # Errors
    ///
    /// Returns a [`RegistrationError`] when something with the same name is registered already.
    pub(crate) fn register(
        app: &mut App,
        solution: &Entity<SolutionService>,
        tests: &Entity<TestExplorerService>,
        options: TestExplorerOptions,
    ) -> Result<Entity<Self>, RegistrationError> {
        let service = app.new(|context| Self::new(solution, tests, options, context));
        Self::register_commands(&service, app)?;
        let shown = service.clone();
        StateRegistry::register(
            app,
            RUN_STATE,
            "Finding and running tests: isRunning, whether a run goes on, from its command to the moment when the list shows how it ended; isFinding, whether tests are being found without a run; of what goes on its number (a run's), its phase (building, finding or running), whether it is being cancelled, foundCount, the tests named so far, testCount, the tests that the run covers, and finishedCount, those that have a result of it; last, the last run that ended, with its number, its ending (finished, incomplete, cancelled, buildFailed, failed, brokenOff or noTests), a message, the numbers of its tests by result and its time, and for an incomplete one noResultCount, the tests that got no result, missingCount, the chosen tests that were not found again, notBuiltCount, the tests whose project is not built, and notBuiltProjectCount, the projects that are not built and whose tests are not known; warningCount and errorCount, what the host of the last or current work wrote; and statusLine, the sentence of the window's status line.",
            Rc::new(move |reader_app| shown.read(reader_app).state(reader_app)),
        )
        .map_err(|id| RegistrationError::DuplicateState { id })?;
        let ending = service.clone();
        let finish = Rc::new(move |exiting_app: &mut App| ending.update(exiting_app, Self::finish_hosts));
        register_exit_work(app, ExitWork { name: OUTPUT_NAME, limit: EXIT_PATIENCE, finish })?;
        Ok(service)
    }

    /// Creates the service for the tests of `solution`, which go to `tests`. Hosts are started as `options` say.
    fn new(solution: &Entity<SolutionService>, tests: &Entity<TestExplorerService>, options: TestExplorerOptions, context: &mut Context<'_, Self>) -> Self {
        let builds = SolutionBuilds::global(context);
        let subscriptions = vec![
            context.observe(solution, |this, _, observer_context| this.follow_solution(observer_context)),
            context.subscribe(&builds, |this, _, event: &SolutionBuildEvent, subscriber_context| this.follow_build(event, subscriber_context)),
            context.observe(tests, |this, _, observer_context| this.follow_rows(observer_context)),
            // No process of tests stays behind when Rustide ends without exiting by itself (TESTEXP-039). gpui waits only a moment here.
            context.on_app_quit(|this, _| {
                let all_gone = this.end_everything();
                async move {
                    let _closed = all_gone.recv().await;
                }
            }),
        ];
        Self {
            solution: solution.clone(),
            tests: tests.clone(),
            options,
            output: None,
            solution_path: None,
            has_looked: false,
            unloaded: HashSet::new(),
            loaded_again: Vec::new(),
            last_serial: 0,
            last_number: 0,
            active: None,
            started_hosts: StartedHosts::default(),
            retired: Vec::new(),
            last: None,
            last_selection: None,
            rebuilt: HashSet::new(),
            finding_problem: None,
            warning_count: 0,
            error_count: 0,
            _subscriptions: subscriptions,
        }
    }

    /// Ends every process of tests by force and gives up what goes on; nothing is started any more. Returns what is closed once all processes are gone.
    fn end_everything(&mut self) -> Receiver<()> {
        self.active = None;
        self.started_hosts.end_all()
    }

    /// Ends every process of tests because Rustide exits, and returns what is ready once they are gone (TESTEXP-039, EXITING-011).
    fn finish_hosts(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        let all_gone = self.end_everything();
        context.notify();
        if all_gone.is_closed() {
            return Task::ready(Ok(()));
        }
        context.background_spawn(async move {
            let _closed = all_gone.recv().await;
            Ok(())
        })
    }

    /// Returns the output named "Tests" to write to, which is registered with the first call: an output's name is taken only once there is something to
    /// write to it (TESTEXP-037). When something else has the name by then, tests are found and run all the same, and what they write is shown nowhere.
    fn written_output(&mut self, app: &mut App) -> OutputText {
        if let Some(output) = &self.output {
            return output.clone();
        }
        let output = OutputService::register(app, OUTPUT_NAME).unwrap_or_else(|name| {
            tracing::error!("something else has taken the output {name}, so what finding and running tests write is shown nowhere");
            OutputText::new(OutputLimits::default())
        });
        self.output.insert(output).clone()
    }

    /// Returns what runs for `test.show-output`: it chooses the output of the tests and shows the Output window (TESTEXP-004).
    pub(crate) fn show_output_handler(service: &Entity<Self>) -> (CommandId, CommandHandler) {
        let shown = service.clone();
        let show: CommandHandler = Rc::new(move |_, app| {
            if shown.read(app).output.is_none() || !OutputService::choose(app, OUTPUT_NAME) {
                return Err("Tests were neither looked for nor run yet, so they have no output.".to_owned());
            }
            show_output_window(app)
        });
        (SHOW_OUTPUT, show)
    }

    /// Registers the commands of runs, which keep `service` alive, and says when each can run.
    fn register_commands(service: &Entity<Self>, app: &mut App) -> Result<(), RegistrationError> {
        for command in RUNNING {
            let id = command.id;
            if id == CANCEL {
                let cancelled = service.clone();
                let cancel = Rc::new(move |_: &CommandArguments, handler_app: &mut App| cancelled.update(handler_app, Self::cancel));
                CommandDispatcher::register(app, command, Some(cancel))?;
                let cancellable = service.clone();
                CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app: &App| cancellable.read(enabled_app).can_cancel()));
                continue;
            }
            let started = service.clone();
            let start = Rc::new(move |arguments: &CommandArguments, handler_app: &mut App| {
                started.update(handler_app, |this, context| this.start_run(id, arguments, context))
            });
            CommandDispatcher::register_starting(app, command, start)?;
            let asked = service.clone();
            CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app: &App| asked.read(enabled_app).can_run(id, enabled_app)));
        }
        Ok(())
    }

    /// Returns whether a run goes on. Finding tests by itself is none.
    pub(crate) fn is_running(&self) -> bool {
        self.active.as_ref().is_some_and(|work| work.run_number.is_some())
    }

    /// Returns whether the first button of the window's toolbar is Cancel: while the tests of a run are found and run (TESTEXP-003).
    pub(crate) fn is_cancel_shown(&self) -> bool {
        self.active.as_ref().is_some_and(|work| work.run_number.is_some() && work.phase != RunPhase::Building)
    }

    /// Returns whether something goes on that is not being cancelled or ending already.
    fn can_cancel(&self) -> bool {
        self.active.as_ref().is_some_and(|work| !work.is_cancelling && work.ending.is_none())
    }

    /// Returns whether the command `id` could start a run: a solution is open and no run goes on (TESTEXP-014, TESTEXP-035), and Repeat Last Run has a run
    /// to repeat (TESTEXP-002).
    fn can_run(&self, id: CommandId, app: &App) -> bool {
        let has_what_it_needs = match id {
            REPEAT_LAST_RUN => self.last_selection.is_some(),
            BOX_RUN | BOX_RUN_ALL => TestBoxService::is_open(app),
            _ => true,
        };
        has_what_it_needs && self.solution.read(app).session().is_some() && !self.is_running()
    }

    /// Returns which tests the command `id` with `arguments` is to run (TESTEXP-030, TESTEXP-110). Those of the last run and those at the caret are named by
    /// [`Self::selector_of`].
    fn scope_of(&self, id: CommandId, arguments: &CommandArguments, app: &App) -> Result<RunScope, String> {
        if id == BOX_RUN || id == BOX_RUN_ALL {
            return TestBoxService::tests_to_run(app, id == BOX_RUN_ALL).map(|names| RunScope::Same(RunSelection::Tests(names)));
        }
        let tests = self.tests.read(app);
        let in_state = |state: TestState, nothing: &str| if tests.rows().count(state) > 0 { Ok(RunScope::State(state)) } else { Err(nothing.to_owned()) };
        if id == RUN {
            if let Some(names) = arguments.get("fullNames") {
                let wanted: Vec<String> = names.lines().map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect();
                if wanted.is_empty() {
                    return Err("fullNames must hold the fully qualified name of a test, or several, one in a line.".to_owned());
                }
                return Ok(RunScope::Names(wanted));
            }
            if let Some(project) = arguments.get("project") {
                return Ok(RunScope::Project(PathBuf::from(project)));
            }
            if let Some(file) = arguments.get("file") {
                return Ok(RunScope::Place(TestPlace { file: PathBuf::from(file), type_name: None, method_name: None }));
            }
            let keys = tests.keys_of(arguments)?;
            if keys.is_empty() {
                return Err("No test is selected.".to_owned());
            }
            Ok(RunScope::Rows(keys))
        } else if id == RUN_FAILED {
            in_state(TestState::Failed, "No test has failed.")
        } else if id == RUN_NOT_RUN {
            in_state(TestState::NotRun, "There is no test that was not run.")
        } else if id == RUN_PASSED {
            in_state(TestState::Passed, "No test has passed.")
        } else {
            Ok(RunScope::All)
        }
    }

    /// Returns what picks the tests that the command `id` with `arguments` is to run out of the tests as they are when it is asked. For the tests at the
    /// caret (TESTEXP-031) the caret and its text are taken here, on the UI thread, and the declarations around it are looked for where the tests are
    /// asked, on a background thread, since that reads the whole text (AGENTS.md rule 24).
    fn selector_of(&self, id: CommandId, arguments: &CommandArguments, app: &App) -> Result<TestSelector, String> {
        if id == RUN_AT_CARET {
            let caret = CaretPlace::of_active_document(app)?;
            return Ok(Box::new(move |model| model.select(&RunScope::Place(caret.test_place()))));
        }
        if id == REPEAT_LAST_RUN {
            let last = self.last_selection.clone().ok_or_else(|| "No tests were run yet.".to_owned())?;
            return Ok(Box::new(move |model| model.select(&RunScope::Same(RunSelection::clone(&last)))));
        }
        let scope = self.scope_of(id, arguments, app)?;
        Ok(Box::new(move |model| model.select(&scope)))
    }

    /// Returns the next serial of work.
    const fn next_serial(&mut self) -> u64 {
        self.last_serial = self.last_serial.saturating_add(1);
        self.last_serial
    }

    /// Returns what a host is asked about: the open solution with its active configuration and platform.
    fn solution_target(&self, app: &App) -> Option<SolutionTarget> {
        let solution = self.solution.read(app);
        let path = solution.session()?.solution().path().to_string_lossy().into_owned();
        let pair = solution.configuration_pair().map(|(configuration, platform)| (configuration.to_owned(), platform.to_owned()));
        let (configuration, platform) = pair.unzip();
        Some((path, configuration, platform))
    }

    /// Returns whether a project of the open solution says that it is a test project.
    fn has_test_project(&self, app: &App) -> bool {
        let Some(session) = self.solution.read(app).session() else { return false };
        let is_test_project = |path: &PathBuf| matches!(session.project_state(path), Some(ProjectState::Loaded(project)) if project.is_test_project);
        session.solution().project_paths().iter().any(is_test_project)
    }

    /// Handles a command that runs tests: starts the run of the tests that the command `id` with `arguments` names, and returns its number. The changed
    /// documents are saved and the solution is built first, then the tests are found again and run (TESTEXP-032).
    fn start_run(&mut self, id: CommandId, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<u64, String> {
        if self.solution.read(context).session().is_none() {
            return Err("No solution is open whose tests could be run.".to_owned());
        }
        if self.is_running() {
            return Err("Tests are running already.".to_owned());
        }
        let select = self.selector_of(id, arguments, context)?;
        // The build is a step of the run, so the windows stay as the run needs them (TESTEXP-032).
        let built = SolutionBuilds::as_step(context, |app| CommandDispatcher::run(BUILD_SOLUTION, &CommandArguments::default(), app));
        let build_number = match built {
            CommandOutcome::Started { operation } => Some(operation),
            CommandOutcome::Failed { message } => return Err(message),
            CommandOutcome::Asked { .. } => return Err("The build asks something first. Run the tests again when that is answered.".to_owned()),
            // Without a feature that builds, the tests run from the files as they are.
            CommandOutcome::Completed | CommandOutcome::NotImplemented { .. } | CommandOutcome::Unknown => None,
        };
        // Tests that are only being found give way: the build replaces the files that they are found in.
        self.give_up_active(context);
        let asked = self.tests.read(context).ask(move |model| ChosenTests::new(select(model)));
        self.last_number = self.last_number.saturating_add(1);
        let mut work = ActiveWork::new(self.next_serial(), Some(self.last_number), CommandDispatcher::origin(context), RunPhase::Building);
        work.build_number = build_number;
        work.asked = Some(asked);
        self.active = Some(work);
        self.finding_problem = None;
        if build_number.is_none() {
            self.begin_hosting(context);
        }
        context.notify();
        Ok(self.last_number)
    }

    /// Goes on with the run after its build: holds builds off, and starts the host as soon as it is known which tests the run covers.
    fn begin_hosting(&mut self, context: &mut Context<'_, Self>) {
        let Some(work) = &mut self.active else { return };
        let Some(asked) = work.asked.take() else { return };
        work.phase = RunPhase::Finding;
        let serial = work.serial;
        work.following = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let Ok(chosen) = asked.recv().await else { return };
            let Ok(asking) = service.update(task_context, |this, update_context| this.ask_participants(serial, &chosen, update_context)) else { return };
            let answers = match asking {
                Some(asked_features) => asked_features.await,
                None => Answers::default(),
            };
            let started = service.update(task_context, |this, update_context| this.start_run_host(serial, chosen, answers, update_context));
            if let Ok(Some(events)) = started {
                Self::take_events(&service, serial, &events, task_context).await;
            }
        }));
        // From now on the tests use the files that a build would replace (TESTEXP-035).
        SolutionBuilds::hold(context, HOLDER, HOLD_REASON);
        context.notify();
    }

    /// Asks the features that take part in the run `serial`, which covers the tests `chosen`, what they add to it, or returns `None` when there is no such
    /// feature or the run will not get as far as its tests (TESTEXP-100).
    fn ask_participants(
        &mut self,
        serial: u64,
        chosen: &ChosenTests,
        context: &mut Context<'_, Self>,
    ) -> Option<impl Future<Output = Answers<Vec<TestCollector>>> + use<>> {
        let work = self.active.as_mut().filter(|active| active.serial == serial && !active.is_cancelling && !chosen.selection.is_empty())?;
        let projects = chosen.projects.as_ref().map(|wanted| {
            let tested = |project: &TestProjectSelection| TestedProject {
                path: PathBuf::from(&project.project_path),
                target_framework: project.target_framework.clone(),
            };
            wanted.iter().map(tested).collect()
        });
        let test_count = match &*chosen.selection {
            RunSelection::All => None,
            RunSelection::Tests(names) => Some(names.len()),
        };
        let plan = TestRunPlan { number: work.run_number?, build_number: work.build_number, projects, test_count };
        let asking = ask_participants(&plan, context)?;
        work.is_shared = true;
        Some(asking)
    }

    /// Starts the host of the run `serial`, which covers the tests `chosen`, with the collectors of `answers`, and returns what receives everything the host
    /// says. Without tests to run, or when the run was cancelled meanwhile, the run ends instead.
    fn start_run_host(
        &mut self,
        serial: u64,
        chosen: ChosenTests,
        answers: Answers<Vec<TestCollector>>,
        context: &mut Context<'_, Self>,
    ) -> Option<Receiver<TestHostEvent>> {
        let work = self.active.as_ref().filter(|active| active.serial == serial)?;
        let (number, origin, is_cancelling) = (work.run_number?, work.origin, work.is_cancelling);
        let ChosenTests { selection, projects, searched } = chosen;
        drop_in_background(self.last_selection.replace(Arc::clone(&selection)), context);
        let target = self.solution_target(context);
        let ending = if is_cancelling || target.is_none() {
            Some(RunEnding::Cancelled)
        } else if selection.is_empty() {
            Some(RunEnding::NoTests)
        } else {
            None
        };
        if let Some(early) = ending {
            drop_in_background(projects, context);
            self.end_run(early, context);
            return None;
        }
        // The build took a while, so whoever is behind it is looked at once more (MCPOPTIONS-066).
        let clearance = match Evaluations::clear_for(context, origin, EvaluationWork::Run) {
            Ok(clearance) => clearance,
            Err(refusal) => {
                drop_in_background(projects, context);
                self.end_run(RunEnding::BrokenOff(refusal), context);
                return None;
            }
        };
        let (solution_path, configuration, platform) = target?;
        // The tests were chosen before the build, and a project can have been unloaded since; the last run can have had tests of one too.
        let projects = match projects {
            Some(mut wanted) => {
                wanted.retain(|project| !self.unloaded.contains(Path::new(&project.project_path)));
                Some(wanted)
            }
            None => self.solution.read(context).session().and_then(loaded_beside_unloaded).map(|loaded| loaded.into_iter().map(all_tests_of).collect()),
        };
        let request = RunTestsRequest { request_id: REQUEST_ID, solution_path, configuration, platform, projects };
        let late = answers.late.into_iter().map(|name| format!("{name} was not ready in time, so the tests run without it."));
        let heading: Vec<String> = iter::once(format!("Test run {number} started.")).chain(late).collect();
        let collectors = answers.said.into_iter().flatten().collect();
        let events = self.start_host((TestHostRequest::Run(request, collectors), clearance), Some(heading.join("\n")), context)?;
        let started = self.active.as_mut()?;
        started.selection = Some(selection);
        started.searched = Some(searched);
        Some(events)
    }

    /// Starts a host for `asked`, a request and what allows it, as the process of what goes on, and returns what receives everything it says. The output is
    /// emptied first and begins with `heading`, if there is one.
    fn start_host(
        &mut self,
        (request, clearance): (TestHostRequest, EvaluationClearance),
        heading: Option<String>,
        context: &mut Context<'_, Self>,
    ) -> Option<Receiver<TestHostEvent>> {
        let serial = self.active.as_ref()?.serial;
        self.warning_count = 0;
        self.error_count = 0;
        self.tests.read(context).change(move |model| model.begin_finding_for(serial));
        let output = TestHostOutput { text: self.written_output(context), heading, predecessors: mem::take(&mut self.retired) };
        let (run, events) = self.started_hosts.start(request, clearance, Arc::clone(&self.options.connect), output)?;
        let work = self.active.as_mut()?;
        work.host = Some(EndOnDrop::new(run));
        work.hosting_started = Some(Instant::now());
        context.notify();
        Some(events)
    }

    /// Finds the tests of the open solution without a run, unless none of its projects is a test project (TESTEXP-010) or Rustide exits. Nothing is built for
    /// it (TESTEXP-114). While an agent has changed what the projects are built from it waits until a person builds, and the status bar says so
    /// (MCPOPTIONS-065).
    fn start_finding(&mut self, context: &mut Context<'_, Self>) {
        if self.active.is_some() || self.started_hosts.is_ending() || !self.has_test_project(context) {
            return;
        }
        let Some((solution_path, configuration, platform)) = self.solution_target(context) else { return };
        let clearance = match Evaluations::clear_for_rustide(context, EvaluationWork::Run) {
            Ok(clearance) => clearance,
            Err(refusal) => return StatusMessage::set(context, refusal),
        };
        let project_paths = self.solution.read(context).session().and_then(loaded_beside_unloaded);
        let request = DiscoverTestsRequest { request_id: REQUEST_ID, solution_path, configuration, platform, project_paths };
        let serial = self.next_serial();
        self.active = Some(ActiveWork::new(serial, None, CommandOrigin::Rustide, RunPhase::Finding));
        self.finding_problem = None;
        let Some(events) = self.start_host((TestHostRequest::Discover(request), clearance), None, context) else { return };
        let following = context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            Self::take_events(&service, serial, &events, task_context).await;
        });
        if let Some(work) = &mut self.active {
            work.following = Some(following);
        }
    }

    /// Hands `events`, which the host of the work `serial` says, to `service`, all that wait at once together, up to the one that says that the host has
    /// ended.
    async fn take_events(service: &WeakEntity<Self>, serial: u64, events: &Receiver<TestHostEvent>, task_context: &mut AsyncApp) {
        loop {
            let batch = TestHostEvent::next_batch(events).await;
            let is_last = batch.last().is_none_or(|event| matches!(event, TestHostEvent::Ended(_)));
            let taken = service.update(task_context, |this, update_context| this.take(serial, batch, update_context));
            if taken.is_err() || is_last {
                return;
            }
        }
    }

    /// Takes over the events `batch`, which the host of the work `serial` said one after the other, unless other work goes on by now or the work is ending
    /// already. The tests change once and the observers are told once, however many events there are, and no test or result is looked at here.
    fn take(&mut self, serial: u64, batch: Vec<TestHostEvent>, context: &mut Context<'_, Self>) {
        let Some(work) = self.active.as_mut().filter(|active| active.serial == serial && active.ending.is_none()) else { return };
        let mut changes: Vec<ModelChange> = Vec::new();
        let mut last = None;
        for event in batch {
            match event {
                TestHostEvent::Discovered(found) => {
                    let TestsDiscoveredNotification { project_path, target_framework, tests, is_last, .. } = found;
                    changes.push(Box::new(move |model| model.add_found(&project_path, &target_framework, tests, is_last)));
                }
                TestHostEvent::RunStarted(test_count) => {
                    // A host says once that the run begins (TESTEXP-124).
                    let (Some(number), Some(selection), RunPhase::Finding) = (work.run_number, work.selection.clone(), work.phase) else { continue };
                    work.phase = RunPhase::Running;
                    work.test_count = Some(test_count);
                    changes.push(Box::new(move |model| model.begin_run(number, &selection)));
                }
                TestHostEvent::Results(reported) if work.phase == RunPhase::Running => {
                    let TestResultsNotification { started_test_identifiers, results, .. } = reported;
                    changes.push(Box::new(move |model| {
                        model.start_tests(&started_test_identifiers);
                        model.finish_tests(results);
                    }));
                }
                TestHostEvent::Collected(collected) => work.collected.push(collected),
                // Results before the run has begun are of nothing that is known (TESTEXP-130).
                TestHostEvent::Results(_) => {}
                TestHostEvent::Outputs { warning_count, error_count } => {
                    self.warning_count = self.warning_count.saturating_add(warning_count);
                    self.error_count = self.error_count.saturating_add(error_count);
                }
                TestHostEvent::Ended(ending) => last = Some(ending),
            }
        }
        if !changes.is_empty() {
            self.tests.read(context).change(move |model| changes.into_iter().for_each(|change| change(model)));
        }
        if let Some(ending) = last {
            self.host_ended(ending, context);
        }
        context.notify();
    }

    /// Takes note that the host of what goes on has ended as `ending` says, and its process is gone.
    fn host_ended(&mut self, ending: TestHostEnding, context: &mut Context<'_, Self>) {
        let Some(work) = &self.active else { return };
        let is_cancelling = work.is_cancelling;
        if work.run_number.is_some() {
            let run_ending = match ending {
                TestHostEnding::Ran(response) => match response.outcome {
                    // After Cancel no test owes a result any more, whatever the host says.
                    TestRequestOutcome::Completed if is_cancelling => RunEnding::Cancelled,
                    TestRequestOutcome::Completed => {
                        self.complete_run(response, context);
                        return;
                    }
                    TestRequestOutcome::Cancelled => RunEnding::Cancelled,
                    TestRequestOutcome::Failed => RunEnding::Failed,
                },
                TestHostEnding::Cancelled | TestHostEnding::Discovered(_) => RunEnding::Cancelled,
                // A process that was asked to stop may end without another word.
                TestHostEnding::Broken(_) | TestHostEnding::NotStarted(_) if is_cancelling => RunEnding::Cancelled,
                TestHostEnding::NotStarted(reason) => RunEnding::BrokenOff(reason),
                TestHostEnding::Broken(reason) => {
                    // A process that ended while it still found the tests leaves all of them without a result.
                    self.begin_unbegun_run(context);
                    RunEnding::BrokenOff(reason)
                }
            };
            self.end_run(run_ending, context);
            return;
        }
        // The process of a host that has found the tests is ended only now, which is work for the operating system that the user interface does not
        // wait for.
        if let Some(mut found) = self.active.take() {
            drop_in_background(found.host.take(), context);
        }
        let problem = match ending {
            TestHostEnding::Discovered(response) => match response.outcome {
                TestRequestOutcome::Completed => {
                    self.rebuilt.clear();
                    self.tests.read(context).change(move |model| model.end_finding(&response.not_built_project_paths));
                    None
                }
                TestRequestOutcome::Cancelled => None,
                TestRequestOutcome::Failed => Some("The tests could not be looked for. The Tests output says why.".to_owned()),
            },
            TestHostEnding::Cancelled | TestHostEnding::Ran(_) => None,
            TestHostEnding::Broken(_) | TestHostEnding::NotStarted(_) if is_cancelling => None,
            TestHostEnding::Broken(reason) | TestHostEnding::NotStarted(reason) => {
                let entry = OutputEntry { text: reason.clone(), project_number: None, message: None };
                self.written_output(context).append_as(OutputLineKind::Error, [entry]);
                Some(reason)
            }
        };
        self.finding_problem = problem;
        context.notify();
    }

    /// Tells the tests that the run which goes on has begun, when its host never said so. They have no result of it then, and show how it ended
    /// (TESTEXP-036, TESTEXP-039).
    fn begin_unbegun_run(&self, context: &App) {
        let Some(work) = self.active.as_ref().filter(|active| active.phase == RunPhase::Finding) else { return };
        if let (Some(number), Some(selection)) = (work.run_number, work.selection.clone()) {
            self.tests.read(context).change(move |model| model.begin_run(number, &selection));
        }
    }

    /// Decides that the run that goes on is over because its host calls it complete with `response`. What it left out is known when the rows of the list
    /// show the end of it (TESTEXP-036, TESTEXP-128).
    fn complete_run(&mut self, response: RunTestsResponse, context: &mut Context<'_, Self>) {
        self.begin_unbegun_run(context);
        let Some(work) = &mut self.active else { return };
        let Some(number) = work.run_number else { return };
        work.ending = Some(RunEnding::Finished);
        work.limit = None;
        let missing_test_count = usize::try_from(response.missing_test_count).unwrap_or(usize::MAX);
        self.tests.read(context).change(move |model| model.complete_run(number, missing_test_count, &response.not_built_project_paths));
        context.notify();
    }

    /// Decides that the run that goes on ends as `ending`. It counts as ended when the rows of the list show that, so that no state says more than they
    /// do (TESTEXP-110).
    fn end_run(&mut self, ending: RunEnding, context: &mut Context<'_, Self>) {
        let Some(work) = &mut self.active else { return };
        let Some(number) = work.run_number else { return };
        let is_broken_off = matches!(ending, RunEnding::BrokenOff(_));
        work.ending = Some(ending);
        work.limit = None;
        self.tests.read(context).change(move |model| model.end_run(number, is_broken_off));
        context.notify();
    }

    /// Tells the features that take part in the run that goes on how it ended, and ends the run for good when they are done (TESTEXP-100).
    fn finish_participants(&mut self, context: &mut Context<'_, Self>) {
        let tally = self.tests.read(context).rows().tally();
        let Some(work) = self.active.as_mut().filter(|active| active.finishing.is_none()) else { return };
        let (Some(number), Some(ending)) = (work.run_number, &work.ending) else { return };
        let ending = match ending {
            RunEnding::Finished | RunEnding::Incomplete(_) => TestRunEnding::Completed,
            RunEnding::Cancelled => TestRunEnding::Cancelled,
            RunEnding::BuildFailed | RunEnding::Failed | RunEnding::BrokenOff(_) | RunEnding::NoTests => TestRunEnding::BrokenOff,
        };
        let collected = mem::take(&mut work.collected);
        let end = TestRunEnd { number, ending, test_count: tally.finished_count(), failed_count: tally.failed_count, collected };
        let telling = tell_participants(&end, context);
        work.finishing = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let answers = telling.await;
            let ended = service.update(task_context, |this, update_context| {
                for name in answers.late {
                    let text = format!("{name} was not done in time after the tests.");
                    this.written_output(update_context).append_as(OutputLineKind::Warning, [OutputEntry { text, project_number: None, message: None }]);
                }
                if let Some(finished) = this.active.as_mut().filter(|active| active.run_number == Some(number)) {
                    finished.is_shared = false;
                }
                this.follow_rows(update_context);
            });
            if ended.is_err() {
                tracing::debug!("a run of tests ended after the Test Explorer was gone");
            }
        }));
    }

    /// Ends the run for good once the rows of the list show how it ended and the features that take part in it are done: says so in the status line and in
    /// the output, and lets builds go on.
    fn follow_rows(&mut self, context: &mut Context<'_, Self>) {
        let rows = self.tests.read(context).rows();
        let (tally, left_out) = (rows.tally(), rows.left_out());
        let is_shown = |work: &ActiveWork| work.ending.is_some() && work.run_number == Some(tally.number) && tally.is_ended;
        if self.active.as_ref().is_some_and(|work| is_shown(work) && work.is_shared) {
            return self.finish_participants(context);
        }
        let Some(work) = self.active.take_if(|work| is_shown(work)) else { return };
        // The request of the process names every chosen test.
        drop_in_background(work.host, context);
        let (Some(number), Some(ending)) = (work.run_number, work.ending) else { return };
        SolutionBuilds::release(context, HOLDER);
        let duration = work.hosting_started.map_or(Duration::ZERO, |started| started.elapsed());
        let ending = if ending == RunEnding::Finished { RunEnding::of_completed(left_out, &tally, work.test_count) } else { ending };
        let ended = EndedRun { number, ending, tally, test_count: work.test_count, duration };
        self.say_how_it_ended(&ended, work.build_number, context);
        self.last = Some(ended);
        self.find_what_was_rebuilt(work.searched.filter(|_| work.phase == RunPhase::Running), context);
        context.notify();
    }

    /// Finds the tests again after a run when builds have built projects whose tests nobody has found since: the run has `searched` some of them, or none when
    /// it ended before that (TESTEXP-010).
    fn find_what_was_rebuilt(&mut self, searched: Option<SearchedProjects>, context: &mut Context<'_, Self>) {
        if let Some(projects) = searched {
            let session = self.solution.read(context).session();
            self.rebuilt.retain(|path| {
                let target_frameworks = match session.and_then(|open| open.project_state(path)) {
                    Some(ProjectState::Loaded(project)) => project.target_frameworks.as_slice(),
                    Some(_) | None => &[],
                };
                !projects.covers(path, target_frameworks)
            });
            drop_in_background(projects, context);
        }
        if self.rebuilt.is_empty() {
            return;
        }
        // What the run wrote still stands in the output, so its warnings and errors go on to be counted.
        let counts = (self.warning_count, self.error_count);
        self.start_finding(context);
        (self.warning_count, self.error_count) = counts;
    }

    /// Returns whether the project at `path` can have tests: it is a test project, or nobody knows yet.
    fn can_have_tests(&self, path: &Path, app: &App) -> bool {
        let session = self.solution.read(app).session();
        !matches!(session.and_then(|open| open.project_state(path)), Some(ProjectState::Loaded(project)) if !project.is_test_project)
    }

    /// Writes how the run `ended` to the output, and when its build `build_number` did not succeed also to the status bar, with the reason when it did not
    /// even start (TESTEXP-032, TESTEXP-039).
    fn say_how_it_ended(&mut self, ended: &EndedRun, build_number: Option<u64>, context: &mut Context<'_, Self>) {
        let text = ended.text();
        let kind = match ended.ending {
            RunEnding::Incomplete(left_out) if left_out.no_result_count > 0 => OutputLineKind::Error,
            RunEnding::Finished | RunEnding::Incomplete(_) | RunEnding::Cancelled | RunEnding::NoTests => OutputLineKind::BuildMessage,
            RunEnding::BuildFailed | RunEnding::Failed | RunEnding::BrokenOff(_) => OutputLineKind::Error,
        };
        self.written_output(context).append_as(kind, [OutputEntry { text: text.clone(), project_number: None, message: None }]);
        if ended.ending == RunEnding::BuildFailed {
            match build_number.and_then(|number| SolutionBuilds::reason_not_started(context, number)) {
                Some(reason) => StatusMessage::set_about_files(context, reason.within("No tests were run, because the build did not start: ", ".")),
                None => StatusMessage::set(context, text),
            }
        }
    }

    /// Handles `test.cancel`: asks the host to stop, and ends it by force when it has not said in time that it has (TESTEXP-034, TESTEXP-039). While the
    /// build before a run goes on, that build is cancelled, and the run ends with it (TESTEXP-003).
    fn cancel(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let cancel_limit = self.options.cancel_limit;
        let Some(work) = self.active.as_mut().filter(|active| !active.is_cancelling && active.ending.is_none()) else {
            return Err("No tests are running.".to_owned());
        };
        work.is_cancelling = true;
        match (&work.host, work.phase) {
            (Some(handle), _) => {
                let run = Arc::clone(handle.run());
                run.cancel();
                let limit = context.background_executor().timer(cancel_limit);
                work.limit = Some(context.background_spawn(async move {
                    limit.await;
                    run.end_by_force();
                }));
            }
            (None, RunPhase::Building) => {
                let outcome = CommandDispatcher::run(CANCEL_BUILD, &CommandArguments::default(), context);
                tracing::debug!(?outcome, "cancelled the build before a run of tests");
            }
            // The tests of the run are being looked up: the run ends when they are known.
            (None, RunPhase::Finding | RunPhase::Running) => {}
        }
        context.notify();
        Ok(())
    }

    /// Gives up what goes on without a word about how it ended: its process is ended, and nothing it still says is taken over.
    fn give_up_active(&mut self, context: &mut Context<'_, Self>) {
        let Some(work) = self.active.take() else { return };
        if let Some(handle) = &work.host {
            self.retired.push(Arc::clone(handle.run()));
        }
        // Ending a process is work for the operating system, which the user interface does not wait for, and the tests of the run can be many.
        drop_in_background((work.host, work.asked, work.selection), context);
    }

    /// Follows the builds of the solution: a run goes on when its build has ended, and tests are found again after any other build. What the build of a run
    /// built is searched by the run or after it (TESTEXP-010).
    fn follow_build(&mut self, event: &SolutionBuildEvent, context: &mut Context<'_, Self>) {
        match event {
            SolutionBuildEvent::Started { .. } => {
                // The build replaces the files in which tests are being found.
                if self.active.as_ref().is_some_and(|work| work.run_number.is_none()) {
                    self.give_up_active(context);
                    context.notify();
                }
            }
            SolutionBuildEvent::Ended { number, has_succeeded, rebuilt_project_paths } => {
                let rebuilt: Vec<PathBuf> = rebuilt_project_paths.iter().filter(|path| self.can_have_tests(path, context)).cloned().collect();
                self.rebuilt.extend(rebuilt);
                let Some(work) = &mut self.active else {
                    self.start_finding(context);
                    return;
                };
                if work.phase != RunPhase::Building || work.build_number != Some(*number) {
                    return;
                }
                // An agent that has answered a question about the build is the one for whom the tests run (BUILD-074).
                if let Some(origin) = SolutionBuilds::origin_of(context, *number) {
                    work.origin = origin;
                }
                if work.is_cancelling {
                    self.end_run(RunEnding::Cancelled, context);
                } else if *has_succeeded {
                    self.begin_hosting(context);
                } else {
                    self.end_run(RunEnding::BuildFailed, context);
                }
            }
        }
    }

    /// Follows the solution: when another one is open, or none, nothing of the one before stays; and once a solution that a person opened has loaded, its
    /// tests are found (TESTEXP-010). After an agent opened one they are not looked for by itself (TESTEXP-114).
    fn follow_solution(&mut self, context: &mut Context<'_, Self>) {
        let solution = self.solution.read(context);
        let open_path = solution.session().map(|session| session.solution().path());
        let (is_loaded, is_opened_by_agent) = (open_path.is_some() && !solution.is_loading(), solution.is_opened_by_agent());
        if open_path != self.solution_path.as_deref() {
            self.solution_path = open_path.map(ToOwned::to_owned);
            self.forget_solution(context);
        }
        self.follow_unloaded(context);
        if is_loaded && !self.has_looked {
            self.has_looked = true;
            self.loaded_again.clear();
            if !is_opened_by_agent {
                self.start_finding(context);
            }
        }
    }

    /// Follows which projects are unloaded: the tests of those that are unloaded now are gone, and those of the ones that were loaded again are found once
    /// these are read, where tests are looked for by themselves (SECTX-058, TESTEXP-114).
    fn follow_unloaded(&mut self, context: &mut Context<'_, Self>) {
        let solution = self.solution.read(context);
        let Some(session) = solution.session() else { return };
        let is_opened_by_agent = solution.is_opened_by_agent();
        let unloaded: HashSet<PathBuf> = session.unloaded_projects().into_iter().collect();
        if unloaded != self.unloaded {
            let gone: HashSet<PathBuf> = unloaded.difference(&self.unloaded).cloned().collect();
            self.loaded_again.extend(self.unloaded.difference(&unloaded).cloned());
            self.loaded_again.retain(|project| !gone.contains(project));
            self.rebuilt.retain(|project| !gone.contains(project));
            self.unloaded = unloaded;
            if !gone.is_empty() {
                let is_only_finding = self.active.as_ref().is_some_and(|work| work.run_number.is_none());
                if is_only_finding {
                    self.give_up_active(context);
                }
                self.tests.read(context).change(move |model| model.forget_projects(&gone));
                if is_only_finding {
                    self.start_finding(context);
                }
            }
        }
        let current = self.solution.read(context).session();
        let is_read = |project: &PathBuf| !matches!(current.and_then(|open| open.project_state(project)), Some(ProjectState::Loading));
        if self.active.is_none() && !self.loaded_again.is_empty() && self.loaded_again.iter().all(is_read) {
            self.loaded_again.clear();
            if !is_opened_by_agent {
                self.start_finding(context);
            }
        }
    }

    /// Forgets everything of the solution that was open: what went on is given up, and its tests, its last run and its output are gone.
    fn forget_solution(&mut self, context: &mut Context<'_, Self>) {
        let is_told = self.active.as_mut().is_some_and(|work| mem::take(&mut work.is_shared) && work.finishing.is_none());
        let shared = self.active.as_ref().filter(|_| is_told).map(|work| (work.run_number, work.host.as_ref().map(|handle| Arc::clone(handle.run()))));
        let finishing = self.active.as_mut().and_then(|work| work.finishing.take());
        self.give_up_active(context);
        match (shared, finishing) {
            (Some((Some(number), host)), _) => Self::end_with_the_solution(number, host, context),
            // The features were told already, and builds wait until they are done.
            (_, Some(waiting)) => context
                .spawn(async move |_, task_context: &mut AsyncApp| {
                    waiting.await;
                    task_context.update(|app| SolutionBuilds::release(app, HOLDER));
                })
                .detach(),
            _ => SolutionBuilds::release(context, HOLDER),
        }
        let (retired, output) = (mem::take(&mut self.retired), self.output.clone());
        context
            .background_spawn(async move {
                for run in retired {
                    run.withdraw();
                }
                // The shell emptied the outputs before this was told, so a text may have been written in between.
                if let Some(text) = output {
                    drop(text.clear());
                }
            })
            .detach();
        self.has_looked = false;
        self.unloaded.clear();
        self.loaded_again.clear();
        self.last = None;
        drop_in_background(self.last_selection.take(), context);
        self.rebuilt.clear();
        self.finding_problem = None;
        self.warning_count = 0;
        self.error_count = 0;
        self.tests.read(context).replace_tests(Vec::new());
        context.notify();
    }

    /// Ends the run `number`, whose solution was closed, for the features that take part in it: once the process of `host` is gone they are told, and builds
    /// are held off until they are done (TESTEXP-100).
    fn end_with_the_solution(number: u64, host: Option<Arc<TestHostRun>>, context: &mut Context<'_, Self>) {
        let is_gone = context.background_spawn(async move {
            if let Some(run) = host {
                run.end_and_wait();
            }
        });
        context
            .spawn(async move |_, task_context: &mut AsyncApp| {
                is_gone.await;
                let end = TestRunEnd { number, ending: TestRunEnding::SolutionClosed, test_count: 0, failed_count: 0, collected: Vec::new() };
                task_context.update(|app| tell_participants(&end, app)).await;
                task_context.update(|app| SolutionBuilds::release(app, HOLDER));
            })
            .detach();
    }

    /// Returns how far the run that goes on is, as the rows of the list show it; nothing of another run.
    fn shown_tally(&self, app: &App) -> RunTally {
        let tally = self.tests.read(app).rows().tally();
        let is_of_active = self.active.as_ref().is_some_and(|work| work.run_number == Some(tally.number));
        if is_of_active { tally } else { RunTally::default() }
    }

    /// Returns what the status line of the window says (TESTEXP-004).
    pub(crate) fn status_line(&self, app: &App) -> String {
        let Some(work) = &self.active else {
            let idle = self.finding_problem.clone().or_else(|| self.last.as_ref().map(EndedRun::text));
            return idle.unwrap_or_else(|| READY.to_owned());
        };
        match work.phase {
            RunPhase::Building => "Waiting for the build to finish".to_owned(),
            RunPhase::Finding => format!("Looking for tests: {} found", self.tests.read(app).rows().found_count(work.serial)),
            RunPhase::Running => {
                let tally = self.shown_tally(app);
                let test_count = work.test_count.map_or(tally.test_count, |count| usize::try_from(count).unwrap_or(usize::MAX));
                format!("Running tests: {} of {test_count} finished", tally.finished_count())
            }
        }
    }

    /// Returns how far what goes on is, or `None` while nothing goes on (TESTEXP-005).
    pub(crate) fn progress(&self, app: &App) -> Option<RunProgress> {
        let work = self.active.as_ref()?;
        let Some(test_count) = work.test_count.filter(|count| *count > 0 && work.phase == RunPhase::Running) else {
            return Some(RunProgress::Unknown);
        };
        let finished = u64::try_from(self.shown_tally(app).finished_count()).unwrap_or(u64::MAX);
        let thousandths = finished.saturating_mul(1_000).checked_div(u64::from(test_count)).unwrap_or(0).min(1_000);
        Some(RunProgress::Share(f32::from(u16::try_from(thousandths).unwrap_or(1_000)) / 1_000.0))
    }

    /// Returns the numbers at the right end of the status line: the warnings and the errors that the host of the last or current work wrote
    /// (TESTEXP-004).
    pub(crate) fn count_texts(&self) -> [String; 2] {
        let counted = |count: usize, one: &str, several: &str| if count == 1 { format!("1 {one}") } else { format!("{count} {several}") };
        [counted(self.warning_count, "Warning", "Warnings"), counted(self.error_count, "Error", "Errors")]
    }

    /// Returns the state `test-explorer.run` (TESTEXP-112).
    fn state(&self, app: &App) -> Value {
        let work = self.active.as_ref();
        let run = work.filter(|active| active.run_number.is_some());
        let tally = self.shown_tally(app);
        json!({
            "isRunning": run.is_some(),
            "isFinding": work.is_some_and(|active| active.run_number.is_none()),
            "number": run.and_then(|active| active.run_number),
            "phase": work.map(|active| active.phase.name()),
            "isCancelling": work.is_some_and(|active| active.is_cancelling),
            "foundCount": work.map(|active| self.tests.read(app).rows().found_count(active.serial)),
            "testCount": run.and_then(|active| active.test_count),
            "finishedCount": run.map(|_| tally.finished_count()),
            "last": self.last.as_ref().map(EndedRun::state),
            "warningCount": self.warning_count,
            "errorCount": self.error_count,
            "statusLine": self.status_line(app),
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_run_service.rs"]
mod tests;
