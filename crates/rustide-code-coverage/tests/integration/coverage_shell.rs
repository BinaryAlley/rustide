//! [`CoverageShell`]: the shell with the text editor and code coverage in it, for the tests of specs/test/code-coverage.md.

use std::{
    fs,
    path::{Path, PathBuf},
};

use gpui::{App, AppContext as _, Entity, TestAppContext};
use rustide_code_coverage::{CodeCoverageOptions, register_code_coverage};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor_view::register_text_editor;
use rustide_host_protocol::{RequestId, TestCollector, TestsCollectedNotification};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DockingService, DocumentWell, SolutionBuilds, SolutionService, StateRegistry, StatusMessage, TestRunEnd, TestRunEnding,
    TestRunPlan, TestRuns, TestedProject, register_shell_commands, register_shell_states,
};
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

/// The source file of the tests. Line 5 runs and line 6 does not.
pub(crate) const CART: &str = "class Cart\n{\n    void Add()\n    {\n        count();\n        total();\n    }\n}\n";

/// The shell with code coverage, in which the tests play the runs of tests.
pub(crate) struct CoverageShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The files, of which `Shop` is the folder of the open solution.
    pub(crate) files: SolutionOnDisk,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// Why builds waited right after code coverage was registered.
    pub(crate) delay_at_start: Option<&'static str>,
}

impl CoverageShell {
    /// Sets up the shell with a solution open whose project `Shop.Tests` has the file `Shop/Shop.Tests/Cart.cs` with [`CART`].
    #[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that works in it")]
    pub(crate) fn new() -> Self {
        let mut files = SolutionOnDisk::new();
        files.write("Shop/Shop.Tests/Cart.cs", CART);
        files.add_project("Shop.Tests", &["Shop/Shop.Tests/Cart.cs"]);
        files.write("coverlet/net8.0/coverlet.collector.dll", "");
        let context = TestAppContext::single();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let coverage = CodeCoverageOptions::new(Some(files.path("coverlet")), files.path("runs"));
        let load = files.load();
        let (solution, delay_at_start) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_commands(app, &solution, &documents).expect("the commands of the shell are registered");
            register_shell_states(app, &solution).expect("the states of the shell are registered");
            register_text_editor(app).expect("the editor is registered");
            register_code_coverage(app, &solution, &documents, &docking, coverage).expect("code coverage is registered");
            solution.update(app, |service, service_context| service.open_load(load, service_context));
            (solution, SolutionBuilds::delayed_for(app))
        });
        context.run_until_parked();
        Self { context, files, solution, delay_at_start }
    }

    /// Returns the path of the source file.
    pub(crate) fn source(&self) -> PathBuf {
        self.files.path("Shop/Shop.Tests/Cart.cs")
    }

    /// Begins a run of tests and returns the collectors that take part.
    pub(crate) fn begin_run(&self, number: u64) -> Vec<TestCollector> {
        let project = TestedProject { path: self.files.path("Shop/Shop.Tests/Shop.Tests.csproj"), target_framework: None };
        let plan = TestRunPlan { number, build_number: None, projects: Some(vec![project]), test_count: Some(1) };
        let asked = self.context.update(|app| TestRuns::prepare(app, &plan));
        self.context.run_until_parked();
        asked.into_iter().flat_map(|(_, task)| self.context.foreground_executor().block_test(task)).collect()
    }

    /// Ends the run `number` as `ending` says, with `results` in the file that `collector` left, if there is one.
    #[expect(clippy::expect_used, reason = "results that cannot be written must fail the test that needs them")]
    pub(crate) fn end_run(&self, number: u64, ending: TestRunEnding, left: Option<(&TestCollector, &str)>) {
        let collected = left.map(|(collector, results)| {
            let path = Path::new(&collector.files_folder).join("0-0-coverage.json");
            fs::create_dir_all(&collector.files_folder).and_then(|()| fs::write(&path, results)).expect("the results are written");
            TestsCollectedNotification {
                request_id: RequestId::new(1),
                collector_name: collector.name.clone(),
                project_path: self.files.path("Shop/Shop.Tests/Shop.Tests.csproj").to_string_lossy().into_owned(),
                target_framework: "net10.0".to_owned(),
                file_paths: vec![path.to_string_lossy().into_owned()],
                messages: Vec::new(),
            }
        });
        let end = TestRunEnd { number, ending, test_count: 1, failed_count: 0, collected: collected.into_iter().collect() };
        let tasks = self.context.update(|app| TestRuns::finish(app, &end));
        self.context.run_until_parked();
        drop(tasks);
    }

    /// Plays the run `number`, which ends with the usual results.
    #[expect(clippy::expect_used, reason = "a run without the collector must fail the test that needs its results")]
    pub(crate) fn run_tests(&self, number: u64) {
        let collectors = self.begin_run(number);
        let collector = collectors.first().expect("the collector takes part");
        self.end_run(number, TestRunEnding::Completed, Some((collector, &self.results())));
    }

    /// Returns the results of a run in which line 5 of the source file ran and line 6 did not.
    pub(crate) fn results(&self) -> String {
        let member = json!({ "Lines": { "5": 2, "6": 0 }, "Branches": [] });
        let class = json!({ "Shop.Tests.Cart": { "System.Void Shop.Tests.Cart::Add()": member } });
        let source = self.source().to_string_lossy().into_owned();
        json!({ "Shop.Tests.dll": { source: class } }).to_string()
    }

    /// Runs the command `id` with the arguments `pairs` as the user does.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Runs the command `id` for an agent, to which the user has given exactly the permissions called `names_on`.
    pub(crate) fn run_as_agent(&self, names_on: &[&'static str], id: &'static str) -> CommandOutcome {
        let given = names_on.iter().copied().collect();
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app);
        let outcome = self.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), given, run));
        self.context.run_until_parked();
        outcome
    }

    /// Returns the state `id`.
    pub(crate) fn state(&self, id: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, id)).unwrap_or_default()
    }

    /// Returns the lines of the state of the active file, each with its number and its kind.
    pub(crate) fn lines(&self) -> Vec<(u64, String)> {
        let state = self.state("code-coverage.file");
        let line = |entry: &Value| Some((entry.get("line")?.as_u64()?, entry.get("kind")?.as_str()?.to_owned()));
        state.get("lines").and_then(Value::as_array).map_or_default(|lines| lines.iter().filter_map(line).collect())
    }
}
