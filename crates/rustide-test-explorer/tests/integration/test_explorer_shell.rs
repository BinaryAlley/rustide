//! [`TestExplorerShell`]: the shell with the Test Explorer in it, for the tests of specs/test/test-explorer.md.
//!
//! The commands are those of TESTEXP-113 and the states those of TESTEXP-112, whose fields are named here: see [`WINDOW_STATE`] and [`TESTS_STATE`]. The debug
//! selectors are fixed here as well; only tests use them.

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use gpui::{App, AppContext as _, Bounds, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, TestAppContext, VisualTestContext, px, size};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor::StructureProvider;
use rustide_host_protocol::MessageToHost;
use rustide_test_explorer::{
    TestExplorerOptions, TestExplorerService, TestItem, TestReport, TestState,
    fixtures::{TestItemFixture, TestItemOverrides},
    register_test_explorer,
};
use rustide_testkit::Override;
use rustide_text::{ByteOffset, LineIndex, TextPosition};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, CommandHandler, DockingService, DocumentEditorFactory, DocumentEntry, DocumentWell, MainWindow, OptionsEntry,
    OutputService, SolutionBuildEvent, SolutionBuilds, SolutionService, StartingCommandHandler, StatePart, StateRegistry, StatusMessage,
    fixtures::expect_other_threads, install_key_bindings, open_main_at_place, register_docking_commands, register_document_editor, register_options_entry,
    register_shell_commands, register_shell_states,
};
use rustide_workspace::{
    HostLaunchOptions, OutputText,
    fixtures::{FakeHostProcess, FakeLanguageHost, SampleSolutionLoad},
};
use serde_json::{Value, json};

use crate::{
    sample_document::SampleDocument,
    test_host::{discovered, finding_ended},
};

/// The state of the window. It has the fields `toolbar`, `statusLine`, `statusCounts`, `progressLine`, `counters`, `columns`, `rows`, `message`,
/// `selectedCount`, `details` and `openMenu`.
pub(crate) const WINDOW_STATE: &str = "test-explorer.window";

/// The state of finding and running tests (TESTEXP-112). It has the fields `isRunning`, `isFinding`, `number`, `phase`, `isCancelling`, `foundCount`,
/// `testCount`, `finishedCount`, `last`, `warningCount`, `errorCount` and `statusLine`.
pub(crate) const RUN_STATE: &str = "test-explorer.run";

/// The command of the feature that builds, which a run of tests uses when there is one.
pub(crate) const BUILD_SOLUTION: &str = "build.build-solution";

/// The command that cancels a build.
pub(crate) const CANCEL_BUILD: &str = "build.cancel";

/// How long a host that was asked to stop gets in these tests before it is ended by force.
pub(crate) const CANCEL_LIMIT: Duration = Duration::from_millis(40);

/// How long to wait for what a host brings. It only guards against a test hanging, also on a machine that is busy with other work.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// The long state with the rows of the list (TESTEXP-112).
pub(crate) const TESTS_STATE: &str = "test-explorer.tests";

/// The command that shows the window.
pub(crate) const SHOW: &str = "view.test-explorer";

/// The command that selects rows: by `row`, the key of a row, or by `fullNames`, and in the way `selection` says (`only`, `toggle` or `range`).
pub(crate) const SELECT: &str = "test.select";

/// The command that unfolds the selected groups, or the one that `row` names, with all groups in them unless `deep` is `false`.
pub(crate) const EXPAND: &str = "test.expand";

/// The command that folds groups, with the arguments of [`EXPAND`].
pub(crate) const COLLAPSE: &str = "test.collapse";

/// The command that unfolds all groups.
pub(crate) const EXPAND_ALL: &str = "test.expand-all";

/// The command that folds all groups.
pub(crate) const COLLAPSE_ALL: &str = "test.collapse-all";

/// The command that opens the source of the selected test, or of the one that `row` names.
pub(crate) const GO_TO_TEST: &str = "test.go-to-test";

/// The project file of the tests of [`sample_tests`].
pub(crate) const PROJECT: &str = "/shop/Shop.Tests/Shop.Tests.csproj";

/// The file that the tests of the class `ScoreTests` are in. It does not exist, and the editor of the shell opens it all the same. Only an absolute path can be
/// opened.
pub(crate) const SCORE_TESTS: &str = if cfg!(windows) { "C:/shop/Shop.Tests/ScoreTests.cs" } else { "/shop/Shop.Tests/ScoreTests.cs" };

/// The names of the rows of [`sample_tests`] with all groups unfolded, each with its level.
pub(crate) const SAMPLE_ROWS: [(usize, &str); 10] = [
    (0, "Shop.Tests (5)"),
    (1, "Shop.Tests.Orders (5)"),
    (2, "CartTests (2)"),
    (3, "Adds_the_price"),
    (3, "Removes_an_item"),
    (2, "ScoreTests (3)"),
    (3, "Counts (2)"),
    (4, "Counts(points: 1)"),
    (4, "Counts(points: 2)"),
    (3, "Starts_at_zero"),
];

/// The size of the main window: high enough for the part below the documents to show all rows of [`SAMPLE_ROWS`].
const WINDOW_SIZE: (f32, f32) = (1600.0, 1600.0);

/// What the commands that stand for the feature that builds did ([`TestExplorerShell::add_build_commands`]).
#[derive(Debug, Default)]
pub(crate) struct FakeBuilds {
    /// The numbers of the builds that Build Solution started.
    pub(crate) started: Rc<RefCell<Vec<u64>>>,
    /// Whether each of them was marked as a step of something else ([`SolutionBuilds::as_step`]).
    pub(crate) steps: Rc<RefCell<Vec<bool>>>,
    /// How often Cancel ran.
    pub(crate) cancel_count: Rc<Cell<usize>>,
}

/// The shell with the Test Explorer and an editor for any file that only has a caret.
pub(crate) struct TestExplorerShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The tool windows.
    pub(crate) docking: Entity<DockingService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The views of the documents opened so far.
    opened: Rc<RefCell<Vec<Entity<SampleDocument>>>>,
    /// Plays every host that finds or runs tests. A host that no test takes is never ready, so that nothing happens by itself.
    pub(crate) host: FakeLanguageHost,
}

impl TestExplorerShell {
    /// Sets up the shell with no solution open and no tests.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        let host = FakeLanguageHost::default();
        let test_options = TestExplorerOptions::with_connection(host.connector()).with_cancel_limit(CANCEL_LIMIT);
        let no_language_host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        Self::with_options(host, test_options, no_language_host)
    }

    /// Sets up the shell with no solution open, whose tests are found and run as `test_options` say. `host` plays the hosts when the options start them
    /// with its connector. A solution that is opened from disk is loaded by the language host that `options` start.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_options(host: FakeLanguageHost, test_options: TestExplorerOptions, options: HostLaunchOptions) -> Result<Self, String> {
        let context = TestAppContext::single();
        expect_other_threads(&context);
        let opened: Rc<RefCell<Vec<Entity<SampleDocument>>>> = Rc::default();
        let editor_opened = Rc::clone(&opened);
        let (solution, documents, docking) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
            register_document_editor(
                app,
                DocumentEditorFactory {
                    id: "sample",
                    can_open: |_| true,
                    open: Rc::new(move |path, open_app| {
                        let view = open_app.new(|view_context| SampleDocument::new(path, view_context));
                        editor_opened.borrow_mut().push(view.clone());
                        DocumentEntry::new(&view, open_app)
                    }),
                },
            );
            register_test_explorer(app, &solution, &docking, test_options).map_err(|error| error.to_string())?;
            Ok::<_, String>((solution, documents, docking))
        })?;
        Ok(Self { context, solution, docking, documents, opened, host })
    }

    /// Returns options that start the hosts of this shell.
    pub(crate) fn options(&self) -> TestExplorerOptions {
        TestExplorerOptions::with_connection(self.host.connector()).with_cancel_limit(CANCEL_LIMIT)
    }

    /// Sets up the shell with a solution open and `tests` found in it.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_tests(tests: Vec<TestItem>) -> Result<Self, String> {
        let mut shell = Self::new()?;
        shell.open_solution();
        shell.find(tests);
        Ok(shell)
    }

    /// Sets up the shell with a solution open and the tests of [`sample_tests`] found in it, whose groups are all unfolded, as groups are at first.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_sample_tests() -> Result<Self, String> {
        Self::with_tests(sample_tests())
    }

    /// Opens a solution as a person does. Nothing is read from disk. One of its projects is a test project, so a host is started to find its tests.
    pub(crate) fn open_solution(&mut self) {
        self.open_solution_as(CommandOrigin::User);
    }

    /// Opens a solution as `origin` does. Nothing is read from disk.
    pub(crate) fn open_solution_as(&mut self, origin: CommandOrigin) {
        drop(self.open_solution_and_keep_the_load(origin));
    }

    /// Opens a solution as `origin` does, and returns its load, through which a test changes what the projects hold. Nothing is read from disk.
    pub(crate) fn open_solution_and_keep_the_load(&mut self, origin: CommandOrigin) -> SampleSolutionLoad {
        let load = SampleSolutionLoad::new();
        let events = load.load();
        let solution = self.solution.clone();
        self.context.update(|app| {
            CommandDispatcher::run_for(app, origin, |origin_app| {
                solution.update(origin_app, |service, service_context| service.open_load(events, service_context));
            });
        });
        load.finish_everything();
        self.context.run_until_parked();
        load
    }

    /// Opens the solution file at `path` as a person does, and waits until it has loaded, for `limit` at most.
    ///
    /// # Errors
    ///
    /// Returns that the solution did not load.
    pub(crate) fn open_solution_at(&self, path: PathBuf, limit: Duration) -> Result<(), String> {
        self.context.update(|app| self.solution.update(app, |service, context| service.open(path, context)));
        let is_open = |shell: &Self| {
            shell.context.read(|app| {
                let service = shell.solution.read(app);
                service.session().is_some() && !service.is_loading()
            })
        };
        if self.wait_within(limit, is_open) { Ok(()) } else { Err("the solution did not load".to_owned()) }
    }

    /// Closes the solution.
    pub(crate) fn close_solution(&mut self) {
        self.solution.update(&mut self.context, SolutionService::close);
        self.context.run_until_parked();
    }

    /// Returns the file of the open solution as a host is told of it.
    pub(crate) fn solution_path(&self) -> Option<String> {
        self.context.read(|app| self.solution.read(app).session().map(|session| session.solution().path().to_string_lossy().into_owned()))
    }

    /// Takes `tests` as all tests of the solution, as whatever finds them does, and lets the window show them.
    pub(crate) fn find(&self, tests: Vec<TestItem>) {
        self.context.update(|app| TestExplorerService::global(app).read(app).replace_tests(tests));
        self.context.run_until_parked();
    }

    /// Takes the results `reports`, as a run does, and lets the window show them.
    pub(crate) fn report(&self, reports: Vec<TestReport>) {
        self.context.update(|app| TestExplorerService::global(app).read(app).report(reports));
        self.context.run_until_parked();
    }

    /// Takes the host that was started next, says that it is ready, and returns it with what it was asked for.
    ///
    /// # Panics
    ///
    /// Panics when no host is started or asked for anything in time, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a host that is not started or not asked must fail the test that plays it")]
    pub(crate) fn next_host(&self) -> (FakeHostProcess, MessageToHost) {
        let mut process = self.host.next_start().expect("a host for tests is started");
        process.send_ready().expect("the host is listened to");
        let request = process.receive().expect("the host is asked for something");
        (process, request)
    }

    /// Lets the application work until `is_met` holds, and returns whether that happened in time. What a host says arrives from another thread, and timers
    /// run on as real time passes.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        self.wait_within(WAIT_LIMIT, is_met)
    }

    /// Does what [`TestExplorerShell::wait_until`] does, and gives up after `limit`.
    pub(crate) fn wait_within(&self, limit: Duration, is_met: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            self.context.run_until_parked();
            if is_met(self) {
                return true;
            }
            thread::park_timeout(Duration::from_millis(2));
            self.context.executor().advance_clock(Duration::from_millis(2));
        }
        false
    }

    /// Adds commands that stand for the feature that builds: Build Solution starts a build whose number it returns, and Cancel does nothing but count.
    /// Returns what the commands did so far.
    ///
    /// # Errors
    ///
    /// Returns why a command could not be registered.
    pub(crate) fn add_build_commands(&self) -> Result<FakeBuilds, String> {
        let builds = FakeBuilds::default();
        let (starting, steps, cancelling) = (Rc::clone(&builds.started), Rc::clone(&builds.steps), Rc::clone(&builds.cancel_count));
        self.context.update(|app| {
            let build: StartingCommandHandler = Rc::new(move |_: &CommandArguments, build_app: &mut App| {
                let number = u64::try_from(starting.borrow().len()).unwrap_or(u64::MAX).saturating_add(1);
                starting.borrow_mut().push(number);
                steps.borrow_mut().push(SolutionBuilds::is_step(build_app));
                SolutionBuilds::report(build_app, SolutionBuildEvent::Started { number });
                Ok(number)
            });
            CommandDispatcher::register_starting(app, Command::new(CommandId::new(BUILD_SOLUTION), "Build Solution"), build)
                .map_err(|error| error.to_string())?;
            let cancel: CommandHandler = Rc::new(move |_: &CommandArguments, _: &mut App| {
                cancelling.set(cancelling.get().saturating_add(1));
                Ok(())
            });
            CommandDispatcher::register(app, Command::new(CommandId::new(CANCEL_BUILD), "Cancel"), Some(cancel)).map_err(|error| error.to_string())
        })?;
        Ok(builds)
    }

    /// Announces the section Test of the options window with its page General, as the app does for the pages that no feature has filled in yet.
    ///
    /// # Errors
    ///
    /// Returns why an entry could not be announced.
    pub(crate) fn announce_options_page(&self) -> Result<(), String> {
        let entries = [("test", "Test", None), ("test.general", "General", Some("test"))];
        self.context.update(|app| {
            entries.into_iter().try_for_each(|(id, name, parent)| {
                register_options_entry(app, OptionsEntry { id, name, parent, place: None, search_words: &[] }).map_err(|error| error.to_string())
            })
        })
    }

    /// Tells the features what a build of the solution did, as the feature that builds does.
    pub(crate) fn report_build(&self, event: SolutionBuildEvent) {
        self.context.update(|app| SolutionBuilds::report(app, event));
        self.context.run_until_parked();
    }

    /// Returns why nobody can build now, if tests hold builds off.
    pub(crate) fn build_hold(&self) -> Option<&'static str> {
        self.context.read(SolutionBuilds::held_for)
    }

    /// Returns the field `field` of the state of finding and running tests, or `null`.
    pub(crate) fn run_state(&self, field: &str) -> Value {
        self.state(RUN_STATE).get(field).cloned().unwrap_or_default()
    }

    /// Returns the field `field` of the last run that ended, or `null`.
    pub(crate) fn last_run(&self, field: &str) -> Value {
        self.run_state("last").get(field).cloned().unwrap_or_default()
    }

    /// Returns the command of the first control of the window's toolbar.
    pub(crate) fn first_button(&self) -> String {
        self.window_state("toolbar").get(0).map_or_default(|control| text_in(control, "command"))
    }

    /// Opens a solution as a person does and plays the host that finds its tests, which names `tests`. Returns when they are listed.
    ///
    /// # Panics
    ///
    /// Panics when the host is not listened to or the tests are not listed in time, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a host that is not listened to must fail the test that plays it")]
    pub(crate) fn open_solution_with(&mut self, tests: &[TestItem]) {
        self.open_solution();
        let (mut process, _) = self.next_host();
        process.send(&discovered(tests, true)).expect("the host is listened to");
        process.send(&finding_ended()).expect("the host is listened to");
        assert!(self.wait_until(|shell| shell.run_state("isFinding") == json!(false)), "{}", self.state(RUN_STATE));
    }

    /// Returns the lines of the output named "Tests", which is chosen for it. An output that nothing was written to cannot be chosen and has no lines.
    pub(crate) fn output_lines(&self) -> Vec<String> {
        self.context.update(|app| {
            if !OutputService::choose(app, "Tests") {
                return Vec::new();
            }
            let (snapshot, _) = OutputService::global(app).read(app).chosen_text();
            (0..snapshot.line_count()).filter_map(|index| snapshot.line(index).map(|line| line.text.to_owned())).collect()
        })
    }

    /// Registers an output named "Tests", as something else than the Test Explorer would that wants the name, and returns its text.
    ///
    /// # Errors
    ///
    /// Returns the name when there is an output with it already.
    pub(crate) fn take_output_name(&self) -> Result<OutputText, &'static str> {
        self.context.update(|app| OutputService::register(app, "Tests"))
    }

    /// Opens the main window, with every command's shortcut bound, goes to the Test Explorer in it, and lets it draw.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        self.context.update(install_key_bindings);
        let (_main_window, window) =
            self.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
        window.simulate_resize(size(px(WINDOW_SIZE.0), px(WINDOW_SIZE.1)));
        window.run_until_parked();
        let mut window = window.clone();
        self.run(SHOW, &[]);
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        window
    }

    /// Runs the command `id` with the arguments `pairs` of names and values, as automation does, and lets what it started settle.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Runs the command `id` on the row named `name`.
    pub(crate) fn run_on(&self, id: &'static str, name: &str) -> CommandOutcome {
        self.run(id, &[("row", &self.key_of(name))])
    }

    /// Selects the row named `name` by command, in the way `selection` names.
    pub(crate) fn select(&self, name: &str, selection: &str) -> CommandOutcome {
        self.run(SELECT, &[("row", &self.key_of(name)), ("selection", selection)])
    }

    /// Returns the value of the state `state`, or `null` when it is not registered.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns the field `field` of the window's state, or `null`.
    pub(crate) fn window_state(&self, field: &str) -> Value {
        self.state(WINDOW_STATE).get(field).cloned().unwrap_or_default()
    }

    /// Returns what the state of the rows says of up to `count` rows from the position `start` on.
    pub(crate) fn part_state(&self, start: usize, count: usize) -> Value {
        self.context.read(|app| StateRegistry::read_part(app, TESTS_STATE, StatePart::new(Some(start), Some(count)))).unwrap_or_default()
    }

    /// Returns the first rows of the list, more than any test with a window looks at.
    pub(crate) fn rows(&self) -> Vec<Value> {
        self.part_state(0, StatePart::MAXIMUM_COUNT).get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Returns the level and the name of each of the first rows, top to bottom.
    pub(crate) fn shown(&self) -> Vec<(usize, String)> {
        let level = |row: &Value| row.get("level").and_then(Value::as_u64).and_then(|level| usize::try_from(level).ok()).unwrap_or(usize::MAX);
        self.rows().iter().map(|row| (level(row), text_in(row, "name"))).collect()
    }

    /// Returns the names of the first rows, top to bottom.
    pub(crate) fn names(&self) -> Vec<String> {
        self.rows().iter().map(|row| text_in(row, "name")).collect()
    }

    /// Returns the names of the rows that are selected, top to bottom.
    pub(crate) fn selected(&self) -> Vec<String> {
        self.rows().iter().filter(|row| row.get("isSelected") == Some(&json!(true))).map(|row| text_in(row, "name")).collect()
    }

    /// Returns the row named `name` as the state lists it, or `null` when it is not shown.
    pub(crate) fn row(&self, name: &str) -> Value {
        self.rows().into_iter().find(|row| text_in(row, "name") == name).unwrap_or_default()
    }

    /// Returns the key of the row named `name`, as a command takes it, or an empty text when it is not shown.
    pub(crate) fn key_of(&self, name: &str) -> String {
        text_in(&self.row(name), "key")
    }

    /// Returns the field `field` of each of the first rows, with the row's name.
    pub(crate) fn fields(&self, field: &str) -> Vec<(String, Value)> {
        self.rows().iter().map(|row| (text_in(row, "name"), row.get(field).cloned().unwrap_or_default())).collect()
    }

    /// Returns the debug selector of the row named `name`.
    ///
    /// # Panics
    ///
    /// Panics when the list does not show it, which makes the test fail.
    #[expect(clippy::panic, reason = "a row that is not shown must fail the test that looks for it")]
    pub(crate) fn row_of(&self, name: &str) -> &'static str {
        let position = self.names().iter().position(|shown| shown == name);
        selector(format!("test-explorer-row-{}", position.unwrap_or_else(|| panic!("no row is named {name:?}"))))
    }

    /// Returns the control of the toolbar that runs `command`, as the window's state lists it.
    pub(crate) fn control(&self, command: &str) -> Value {
        let controls = self.window_state("toolbar");
        controls.as_array().and_then(|all| all.iter().find(|control| text_in(control, "command") == command)).cloned().unwrap_or_default()
    }

    /// Returns the counter named `name`, as the window's state lists it, or `null` when it is not shown.
    pub(crate) fn counter(&self, name: &str) -> Value {
        let counters = self.window_state("counters");
        counters.as_array().and_then(|all| all.iter().find(|counter| text_in(counter, "name") == name)).cloned().unwrap_or_default()
    }

    /// Returns the text of the column `column` in every row on the screen, top down.
    pub(crate) fn cells(&self, column: &str) -> Vec<String> {
        let rows = self.window_state("rows").as_array().cloned().unwrap_or_default();
        rows.iter().map(|row| text_in(row, column)).collect()
    }

    /// Returns whether the command `id` can run now.
    pub(crate) fn is_enabled(&self, id: &'static str) -> bool {
        self.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))
    }

    /// Returns what the status bar says.
    pub(crate) fn status_bar(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Opens the file at `path`, which need not exist, and returns its view.
    ///
    /// # Panics
    ///
    /// Panics when the file does not open, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a document that does not open must fail the test that needs it")]
    pub(crate) fn open_document(&mut self, path: &str) -> Entity<SampleDocument> {
        let opened = self.context.update(|app| open_main_at_place(Path::new(path), None, app));
        self.context.run_until_parked();
        assert_eq!(opened, Ok(()), "{path} does not open");
        self.opened.borrow().last().cloned().expect("the editor of the shell made a view")
    }

    /// Opens the file at `path`, which need not exist, and gives its document `text`, whose declarations `structure` knows.
    pub(crate) fn open_document_with(&mut self, path: &str, text: &str, structure: Option<Arc<dyn StructureProvider>>) {
        let view = self.open_document(path);
        view.update(&mut self.context, |document, context| document.set_text(text, structure, context));
        self.context.run_until_parked();
    }

    /// Puts the caret of the document that was opened last in the line `line`, `column` bytes in, both counted from 0.
    ///
    /// # Panics
    ///
    /// Panics when no document was opened, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a caret without a document must fail the test that puts it")]
    pub(crate) fn put_caret(&mut self, line: usize, column: usize) {
        let view = self.opened.borrow().last().cloned().expect("a document was opened");
        view.update(&mut self.context, |document, context| {
            document.caret = TextPosition::new(LineIndex::new(line), ByteOffset::new(column));
            context.notify();
        });
        self.context.run_until_parked();
    }

    /// Returns the path of the active document and the line before its caret, counted from 0.
    pub(crate) fn active_document(&self) -> Option<(PathBuf, usize)> {
        self.context.read(|app| {
            let active = self.documents.read(app).active()?.path().to_path_buf();
            let opened = self.opened.borrow();
            let view = opened.iter().rev().find(|view| view.read(app).path == active)?.read(app);
            Some((active, view.caret.line.get()))
        })
    }
}

/// Returns a test of the class `class` in the namespace `Shop.Tests.Orders` of [`PROJECT`], whose method is `method` and which the list names `name`, at the
/// line `line` of the class's file.
pub(crate) fn test_of(fixture: &mut TestItemFixture, class: &str, method: &str, name: &str, line: u32) -> TestItem {
    let file = if class == "ScoreTests" { PathBuf::from(SCORE_TESTS) } else { PathBuf::from(format!("/shop/Shop.Tests/{class}.cs")) };
    fixture.create_with(TestItemOverrides {
        project_path: Override::Fixed(PathBuf::from(PROJECT)),
        target_framework: Override::Fixed("net11.0".to_owned()),
        fully_qualified_name: Override::Fixed(format!("Shop.Tests.Orders.{class}.{method}")),
        namespace_name: Override::Fixed(Some("Shop.Tests.Orders".to_owned())),
        class_name: Override::Fixed(Some(class.to_owned())),
        method_name: Override::Fixed(Some(method.to_owned())),
        name: Override::Fixed(name.to_owned()),
        source: Override::Fixed(Some((file, line))),
        traits: Override::Fixed(Vec::new()),
        ..TestItemOverrides::default()
    })
}

/// Returns five tests of one project: two of the class `CartTests`, and of `ScoreTests` two cases of the method `Counts` and one more test, which is the last
/// when they are sorted.
pub(crate) fn sample_tests() -> Vec<TestItem> {
    let mut fixture = TestItemFixture::default();
    vec![
        test_of(&mut fixture, "ScoreTests", "Counts", "Counts(points: 2)", 22),
        test_of(&mut fixture, "CartTests", "Removes_an_item", "Removes_an_item", 30),
        test_of(&mut fixture, "ScoreTests", "Starts_at_zero", "Starts_at_zero", 40),
        test_of(&mut fixture, "ScoreTests", "Counts", "Counts(points: 1)", 22),
        test_of(&mut fixture, "CartTests", "Adds_the_price", "Adds_the_price", 12),
    ]
}

/// Returns `count` tests of one class of [`PROJECT`], named `Test00000` and on.
pub(crate) fn numbered_tests(count: usize) -> Vec<TestItem> {
    let mut fixture = TestItemFixture::default();
    (0..count)
        .map(|number| {
            let name = format!("Test{number:05}");
            test_of(&mut fixture, "ManyTests", &name, &name, 10)
        })
        .collect()
}

/// Returns what a run says of the test of `tests` that the list names `name`: its `state` after `microseconds`, with `message` as its message.
///
/// # Panics
///
/// Panics when no test has the name, which makes the test fail.
#[expect(clippy::expect_used, reason = "a test that is not there must fail the test that reports on it")]
pub(crate) fn report_of(tests: &[TestItem], name: &str, state: TestState, microseconds: u64, message: Option<&str>) -> TestReport {
    let test = tests.iter().find(|test| test.name == name).expect("a test has this name");
    TestReport {
        project_path: test.project_path.clone(),
        target_framework: test.target_framework.clone(),
        test_identifier: test.identifier.clone(),
        state,
        duration_microseconds: microseconds,
        message: message.map(str::to_owned),
        stack_trace: None,
        standard_output: None,
        is_outdated: false,
    }
}

/// Returns the text in the field `field` of `value`, the empty text when there is none, or any other value as JSON.
pub(crate) fn text_in(value: &Value, field: &str) -> String {
    match value.get(field) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other @ (Value::Bool(_) | Value::Number(_) | Value::Array(_) | Value::Object(_))) => other.to_string(),
    }
}

/// Returns `text` as a debug selector, which gpui only takes when it lives as long as the program.
pub(crate) fn selector(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Returns where the element with the debug selector `selector` is drawn.
///
/// # Panics
///
/// Panics when it is not drawn, which makes the test fail.
#[expect(clippy::panic, reason = "an element that is not drawn must fail the test that looks for it")]
pub(crate) fn bounds_of(window: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    window.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not drawn"))
}

/// Clicks the middle of the element with the debug selector `selector` with `button`, for the `click_count`th time in a row, while `modifiers` are held.
pub(crate) fn press_on(window: &mut VisualTestContext, selector: &'static str, button: MouseButton, modifiers: Modifiers, click_count: usize) {
    let position = bounds_of(window, selector).center();
    window.simulate_event(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
    window.simulate_event(MouseUpEvent { button, position, modifiers, click_count });
    window.run_until_parked();
}

/// Clicks the middle of the element with the debug selector `selector`.
pub(crate) fn click(window: &mut VisualTestContext, selector: &'static str) {
    press_on(window, selector, MouseButton::Left, Modifiers::none(), 1);
}

/// Double-clicks the middle of the element with the debug selector `selector`.
pub(crate) fn double_click(window: &mut VisualTestContext, selector: &'static str) {
    click(window, selector);
    press_on(window, selector, MouseButton::Left, Modifiers::none(), 2);
}

/// Presses `keys` one after the other, and lets what they started settle.
pub(crate) fn press(window: &mut VisualTestContext, keys: &str) {
    window.simulate_keystrokes(keys);
    window.run_until_parked();
}
