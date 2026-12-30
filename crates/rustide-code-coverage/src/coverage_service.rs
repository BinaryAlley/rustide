//! The [`CoverageService`] type.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::SystemTime,
};

use gpui::{App, AppContext as _, Context, Entity, Subscription, Task};
use rustide_host_protocol::{TestCollector, TestOutputSeverity, TestsCollectedNotification};
use rustide_platform::{PathDestination, PathMap};
use rustide_user_interface::{
    OutputService, SettingsRegistry, SolutionBuilds, SolutionService, StatusMessage, TestRunEnd, TestRunEnding, TestRunParticipant, TestRunPlan, TestRuns,
};
use rustide_workspace::{OutputEntry, OutputLimits, OutputLineKind, OutputText};

use crate::{
    code_coverage_options::CodeCoverageOptions,
    coverage_results::CoverageResults,
    coverage_scope::CoverageScope,
    coverage_settings::ENABLED,
    kept_files::PutBack,
    missing_projects::MissingProjects,
    run_folder::{COLLECTOR_NAME, RunFolder, recover_runs},
    run_reading::{ReadRun, read_run},
};

/// What the feature and its output are called.
const NAME: &str = "Code Coverage";

/// Who holds builds off while files are put back.
const HOLDER: &str = "code-coverage.recovery";

/// The coverage that the last run gave.
#[derive(Debug)]
pub(crate) struct RunCoverage {
    /// What was measured.
    pub(crate) results: CoverageResults,
    /// From when the tested sources are: a file that was written later is another one now (COVERAGE-041).
    pub(crate) tested_at: SystemTime,
    /// When the run ended.
    pub(crate) ended_at: SystemTime,
    /// How many tests ran.
    pub(crate) test_count: usize,
}

/// A run of tests that is going on, for which coverage is on.
#[derive(Debug)]
struct CurrentRun {
    /// The number of the run.
    number: u64,
    /// From when the tested sources are.
    tested_at: SystemTime,
    /// What counts.
    scope: CoverageScope,
    /// The folder of the run, or why there is none.
    folder: Result<RunFolder, String>,
}

/// Takes coverage while tests run, and has the results of the last run.
pub(crate) struct CoverageService {
    /// Where it finds what it needs.
    options: CodeCoverageOptions,
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The solution file that the results belong to.
    solution_path: Option<PathBuf>,
    /// The output, from the first line that was written to it.
    output: Option<OutputText>,
    /// The run that is going on.
    current: Option<CurrentRun>,
    /// The coverage of the last run that gave any.
    coverage: Option<Arc<RunCoverage>>,
    /// Why the last run gave none.
    failure: Option<String>,
    /// The files that were found to have changed since the run ended.
    changed_files: PathMap<()>,
    /// The file that the state of a file shows, while somebody has chosen one.
    chosen_file: Option<PathBuf>,
    /// The file that the state of a file was read for last, with where its path was found to lead then.
    followed_file: Option<(PathBuf, PathDestination)>,
    /// The subscription to the solution.
    _subscription: Subscription,
}

impl CoverageService {
    /// Creates the service for `solution`, has it take part in every run of tests, and puts back what an earlier run may have left.
    pub(crate) fn register(app: &mut App, solution: &Entity<SolutionService>, options: CodeCoverageOptions) -> Entity<Self> {
        let runs_folder = options.runs_folder.clone();
        let service = app.new(|context| {
            let subscription = context.observe(solution, |this: &mut Self, _, observer_context| this.follow_solution(observer_context));
            Self {
                options,
                solution: solution.clone(),
                solution_path: None,
                output: None,
                current: None,
                coverage: None,
                failure: None,
                changed_files: PathMap::default(),
                chosen_file: None,
                followed_file: None,
                _subscription: subscription,
            }
        });
        let (prepared, finished) = (service.clone(), service.clone());
        TestRuns::register(
            app,
            TestRunParticipant {
                name: NAME,
                prepare: Rc::new(move |plan, prepare_app| prepared.update(prepare_app, |this, context| this.prepare(plan, context))),
                finish: Rc::new(move |end, finish_app| finished.update(finish_app, |this, context| this.finish(end, context))),
            },
        );
        service.update(app, |_, context| Self::recover_at_start(runs_folder, context));
        service
    }

    /// Returns the coverage of the last run that gave any.
    pub(crate) const fn coverage(&self) -> Option<&Arc<RunCoverage>> {
        self.coverage.as_ref()
    }

    /// Returns whether a run is going on for which coverage is taken.
    pub(crate) const fn is_running(&self) -> bool {
        self.current.is_some()
    }

    /// Returns why the last run gave no coverage although it was on.
    pub(crate) fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    /// Returns the files that were found to have changed since the run.
    pub(crate) const fn changed_files(&self) -> &PathMap<()> {
        &self.changed_files
    }

    /// Returns the solution file that the results belong to.
    pub(crate) fn solution_path(&self) -> Option<&Path> {
        self.solution_path.as_deref()
    }

    /// Returns the output, once something was written to it.
    pub(crate) const fn output(&self) -> Option<&OutputText> {
        self.output.as_ref()
    }

    /// Returns whether the file at `path` was found to have changed since the run.
    pub(crate) fn is_changed(&self, path: &Path) -> bool {
        self.changed_files.contains(path)
    }

    /// Notes that the file at `path` is another one now than was tested.
    pub(crate) fn note_changed(&mut self, path: &Path, context: &mut Context<'_, Self>) {
        if self.changed_files.insert(path, ()).is_none() {
            context.notify();
        }
    }

    /// Returns the file that the state of a file shows, while somebody has chosen one.
    pub(crate) fn chosen_file(&self) -> Option<&Path> {
        self.chosen_file.as_deref()
    }

    /// Chooses the file that the state of a file shows, or the active document with `None`.
    pub(crate) fn choose_file(&mut self, path: Option<PathBuf>, context: &mut Context<'_, Self>) {
        self.chosen_file = path;
        context.notify();
    }

    /// Returns where the path of the file at `path` was found to lead, or `None` while nobody has looked.
    pub(crate) fn destination(&self, path: &Path) -> Option<&PathDestination> {
        let followed = self.followed_file.as_ref().filter(|(known, _)| known == path).map(|(_, destination)| destination);
        followed.or_else(|| Some(&self.coverage.as_ref()?.results.file_at(path)?.destination))
    }

    /// Notes that the path of the file at `path` leads to `destination`.
    pub(crate) fn note_destination(&mut self, path: PathBuf, destination: PathDestination) {
        self.followed_file = Some((path, destination));
    }

    /// Forgets all results until the next run (COVERAGE-026).
    ///
    /// # Errors
    ///
    /// Returns a sentence when there are none.
    pub(crate) fn clear(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.coverage.is_none() {
            return Err("There are no coverage results.".to_owned());
        }
        self.forget_results(context);
        Ok(())
    }

    /// Forgets the results and what is known about them.
    fn forget_results(&mut self, context: &mut Context<'_, Self>) {
        self.coverage = None;
        self.failure = None;
        self.changed_files = PathMap::default();
        context.notify();
    }

    /// Forgets the results when another solution is open now, or none (COVERAGE-009).
    fn follow_solution(&mut self, context: &mut Context<'_, Self>) {
        let path = self.solution.read(context).session().map(|session| session.solution().path().to_path_buf());
        if path != self.solution_path {
            self.solution_path = path;
            self.chosen_file = None;
            self.forget_results(context);
        }
    }

    /// Puts back in the background what earlier runs left. A build that is started meanwhile waits, since it could take a changed assembly for its own
    /// (COVERAGE-011).
    fn recover_at_start(runs_folder: PathBuf, context: &mut Context<'_, Self>) {
        SolutionBuilds::delay(context, HOLDER, "Files that an earlier run of tests has changed are being put back.");
        let recovering = context.background_spawn(async move { recover_runs(&runs_folder) });
        context
            .spawn(async move |service, task_context| {
                let outcome = recovering.await;
                let told = service.update(task_context, |this, service_context| {
                    SolutionBuilds::end_delay(service_context, HOLDER);
                    this.write_put_back(&outcome, service_context);
                });
                if told.is_err() {
                    tracing::debug!("Rustide ended while files were put back");
                }
            })
            .detach();
    }

    /// Returns the collector for the run `plan`, or none while coverage is off or cannot be taken. The run goes on in every case (COVERAGE-003).
    fn prepare(&mut self, plan: &TestRunPlan, context: &mut Context<'_, Self>) -> Task<Vec<TestCollector>> {
        self.current = None;
        let is_enabled = SettingsRegistry::get(context, &ENABLED);
        let scope = self.solution.read(context).session().map(|session| CoverageScope::new(session, plan));
        let Some(scope) = scope.filter(|_| is_enabled) else {
            context.notify();
            return Task::ready(Vec::new());
        };
        let tested_at = plan.build_number.and_then(|number| SolutionBuilds::went_on_at(context, number)).unwrap_or_else(SystemTime::now);
        let assemblies = scope.assemblies.clone();
        let folder = Err("Getting ready for the run took too long.".to_owned());
        let number = plan.number;
        self.current = Some(CurrentRun { number, tested_at, scope, folder });
        context.notify();
        let options = self.options.clone();
        let preparing = context.background_spawn(async move {
            let recovered = recover_runs(&options.runs_folder);
            let prepared = if recovered.has_changed_files {
                // To measure on top of what was not put back would keep the changed files as the originals.
                Err("Files that an earlier run has changed could not be put back.".to_owned())
            } else {
                RunFolder::create(&options.runs_folder)
                    .and_then(|created| created.collector(options.collector_folder.as_deref(), &assemblies).map(|collector| (created, collector)))
            };
            (recovered, prepared)
        });
        context.spawn(async move |service, task_context| {
            let (recovered, prepared) = preparing.await;
            let taken = service.update(task_context, |this, service_context| {
                this.write_put_back(&recovered, service_context);
                this.take_prepared(number, prepared)
            });
            taken.unwrap_or_default()
        })
    }

    /// Notes what came of preparing the run `number`, and returns its collector.
    fn take_prepared(&mut self, number: u64, prepared: Result<(RunFolder, TestCollector), String>) -> Vec<TestCollector> {
        let Some(current) = self.current.as_mut().filter(|current| current.number == number) else { return Vec::new() };
        match prepared {
            Ok((folder, collector)) => {
                current.folder = Ok(folder);
                vec![collector]
            }
            Err(reason) => {
                current.folder = Err(reason);
                Vec::new()
            }
        }
    }

    /// Takes the results of the run that ended as `end` says. The task ends when nothing is left to put back and the results are there.
    fn finish(&mut self, end: TestRunEnd, context: &mut Context<'_, Self>) -> Task<()> {
        let Some(current) = self.current.take_if(|current| current.number == end.number) else { return Task::ready(()) };
        context.notify();
        let CurrentRun { tested_at, scope, folder, .. } = current;
        let folder = match folder {
            Ok(folder) => folder,
            Err(reason) => {
                self.give_no_coverage(&end, reason, context);
                return Task::ready(());
            }
        };
        let collected: Vec<TestsCollectedNotification> =
            end.collected.iter().filter(|left| left.collector_name.eq_ignore_ascii_case(COLLECTOR_NAME)).cloned().collect();
        self.write_messages(&collected, context);
        let solution_path = self.solution_path.clone();
        let is_wanted = end.ending == TestRunEnding::Completed;
        let working = context.background_spawn(async move {
            let put_back = folder.put_back();
            let read = if is_wanted { read_run(&collected, &folder.results(), &scope, tested_at) } else { ReadRun::default() };
            folder.delete();
            (put_back, read, MissingProjects::new(&scope.test_projects, &collected))
        });
        context.spawn(async move |service, task_context| {
            let (put_back, read, missing) = working.await;
            let taken = service.update(task_context, |this, service_context| {
                this.write_put_back(&put_back, service_context);
                if this.solution_path == solution_path {
                    this.take_results(&end, read, &missing, tested_at, service_context);
                }
            });
            if taken.is_err() {
                tracing::debug!("Rustide ended while results were read");
            }
        })
    }

    /// Writes about the projects `missing`, for which there is no coverage. `has_results` says whether the others of the run have some.
    fn write_missing(&mut self, missing: &MissingProjects, has_results: bool, app: &mut App) {
        let sentence = "gave no coverage: none of its tests ran, or it runs them only on Microsoft.Testing.Platform, which Rustide does not support yet.";
        let said_of = |paths: &[PathBuf], said: &str| paths.iter().map(|path| format!("{} {said}", path.display())).collect();
        self.write(OutputLineKind::Warning, said_of(&missing.failed, sentence), app);
        if has_results {
            self.write(OutputLineKind::Information, said_of(&missing.without_code, "has no code that counts."), app);
        }
    }

    /// Takes what was `read` for the run that ended as `end` says, for the sources of `tested_at`. The projects `missing` gave nothing.
    fn take_results(&mut self, end: &TestRunEnd, read: ReadRun, missing: &MissingProjects, tested_at: SystemTime, context: &mut Context<'_, Self>) {
        let ReadRun { results, problems } = read;
        self.write(OutputLineKind::Warning, problems, context);
        if end.ending == TestRunEnding::Completed {
            self.write_missing(missing, results.is_some(), context);
        }
        let Some(results) = results else {
            let reason = match end.ending {
                TestRunEnding::Completed => "The collector left no results that can be read.",
                TestRunEnding::Cancelled => "The run was cancelled.",
                TestRunEnding::BrokenOff => "The tests stopped before their end.",
                TestRunEnding::SolutionClosed => return,
            };
            return self.give_no_coverage(end, reason.to_owned(), context);
        };
        let numbers = results.summary();
        let line = format!(
            "{} tests covered {} of {} lines and {} of {} branches, in {} files.",
            end.test_count,
            numbers.covered_lines,
            numbers.coverable_lines,
            numbers.covered_branches,
            numbers.branches,
            results.files().len()
        );
        self.write(OutputLineKind::Information, vec![line], context);
        self.changed_files = PathMap::default();
        for file in results.files().iter().filter(|file| file.is_changed) {
            self.changed_files.insert(&file.path, ());
        }
        self.failure = None;
        self.coverage = Some(Arc::new(RunCoverage { results, tested_at, ended_at: SystemTime::now(), test_count: end.test_count }));
        context.notify();
    }

    /// Notes and says that the run that ended as `end` says gave no coverage because of `reason`. Earlier results stay (COVERAGE-006, COVERAGE-091).
    fn give_no_coverage(&mut self, end: &TestRunEnd, reason: String, context: &mut Context<'_, Self>) {
        if end.ending == TestRunEnding::SolutionClosed {
            return;
        }
        let text = format!("The test run gave no code coverage. {reason}");
        self.write(OutputLineKind::Warning, vec![text.clone()], context);
        StatusMessage::set(context, text);
        self.failure = Some(reason);
        context.notify();
    }

    /// Writes what the collector and the host said about each project.
    fn write_messages(&mut self, collected: &[TestsCollectedNotification], app: &mut App) {
        for left in collected {
            for message in &left.messages {
                let kind = match message.severity {
                    TestOutputSeverity::Information => OutputLineKind::Information,
                    TestOutputSeverity::Warning => OutputLineKind::Warning,
                    TestOutputSeverity::Error => OutputLineKind::Error,
                };
                self.write(kind, vec![format!("{} ({}): {}", left.project_path, left.target_framework, message.text)], app);
            }
        }
    }

    /// Writes what came of putting files back.
    fn write_put_back(&mut self, outcome: &PutBack, app: &mut App) {
        let restored = outcome.restored.iter().map(|path| format!("{} was put back as it was before a run of tests.", path.display())).collect();
        self.write(OutputLineKind::Information, restored, app);
        self.write(OutputLineKind::Information, outcome.left_alone.clone(), app);
        self.write(OutputLineKind::Error, outcome.failures.clone(), app);
    }

    /// Writes `lines` to the output, which is there from the first line on.
    fn write(&mut self, kind: OutputLineKind, lines: Vec<String>, app: &mut App) {
        if lines.is_empty() {
            return;
        }
        let output = self.output.get_or_insert_with(|| {
            OutputService::register(app, NAME).unwrap_or_else(|name| {
                tracing::error!("something else has taken the output {name}, so what code coverage writes is shown nowhere");
                OutputText::new(OutputLimits::default())
            })
        });
        output.append_as(kind, lines.into_iter().map(|text| OutputEntry { text, project_number: None, message: None }));
    }
}
