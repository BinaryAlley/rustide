//! [`TestsShell`]: the workbench with the solution `Shop`, whose tests are found and run by a program that says what the test wrote, for the tests of
//! specs/test/test-explorer.md that need a host.

use std::{
    collections::BTreeSet,
    error::Error,
    fs, io,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::{TestAppContext, VisualTestContext};
use rustide::Workbench;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, LanguageHost, StateRegistry,
    fixtures::{expect_other_threads, switch_agent_permissions_on, switch_mcp},
};
use rustide_workspace::fixtures::{FakeLanguageHost, FakeTestHostProgram};
use serde_json::{Value, json};

use crate::workbench::{git_that_reads_nothing, open_solution_as_a_person, open_window, wait_until_loaded};

/// The state with the rows of the list of tests.
pub(crate) const TESTS: &str = "test-explorer.tests";

/// The state of the run.
pub(crate) const RUN: &str = "test-explorer.run";

/// The state of the window.
pub(crate) const WINDOW: &str = "test-explorer.window";

/// How long to wait for what the answer of a host brings. It only guards against a test hanging, also on a machine that is busy with other work: a time
/// limit of the application passes on its clock, which a wait moves on a little with each look, so that it takes the longer the busier the machine is.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// The message of the test that fails in the [`usual_run`].
pub(crate) const FAILURE: &str = "Expected 3 but found 4";

/// The namespace of every test of `Shop`.
const NAMESPACE: &str = "Shop.Tests";

/// A test of the solution `Shop`, as its host names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ShopTest {
    /// What identifies it for the host.
    pub(crate) identifier: &'static str,
    /// Its fully qualified name.
    pub(crate) full_name: &'static str,
    /// The name of its class.
    class_name: &'static str,
    /// The name of its method.
    method_name: &'static str,
    /// The line of its method in the file of its class.
    pub(crate) line: u32,
}

/// A test of the class `CartTests`.
pub(crate) const ADDS: ShopTest = ShopTest {
    identifier: "shop-tests|net10.0|1",
    full_name: "Shop.Tests.CartTests.Adds_the_price",
    class_name: "CartTests",
    method_name: "Adds_the_price",
    line: 12,
};

/// Another test of the class `CartTests`.
pub(crate) const REMOVES: ShopTest = ShopTest {
    identifier: "shop-tests|net10.0|2",
    full_name: "Shop.Tests.CartTests.Removes_an_item",
    class_name: "CartTests",
    method_name: "Removes_an_item",
    line: 20,
};

/// A third test of the class `CartTests`.
pub(crate) const COUNTS: ShopTest = ShopTest {
    identifier: "shop-tests|net10.0|3",
    full_name: "Shop.Tests.CartTests.Counts_the_items",
    class_name: "CartTests",
    method_name: "Counts_the_items",
    line: 28,
};

/// The test of the class `LinkedTests`, whose file is outside the solution's folder.
pub(crate) const LINKED: ShopTest = ShopTest {
    identifier: "shop-tests|net10.0|4",
    full_name: "Shop.Tests.LinkedTests.Reads_a_shared_file",
    class_name: "LinkedTests",
    method_name: "Reads_a_shared_file",
    line: 5,
};

/// The tests of `Shop`, in the order in which its host names them.
pub(crate) const SHOP_TESTS: [ShopTest; 4] = [ADDS, REMOVES, COUNTS, LINKED];

/// The files of the solution `Shop` on disk: the solution with its test project `Shop.Tests`, and one file of that project in a folder of its own.
#[derive(Debug)]
pub(crate) struct ShopFiles {
    /// The solution's folder; removed when the value is dropped.
    folder: tempfile::TempDir,
    /// A folder outside the solution's; removed when the value is dropped.
    outside: tempfile::TempDir,
}

impl ShopFiles {
    /// Writes the files.
    fn write() -> io::Result<Self> {
        let files = Self { folder: tempfile::tempdir()?, outside: tempfile::tempdir()? };
        let lines = "// a line of the file\n".repeat(40);
        fs::create_dir_all(files.folder.path().join("Shop.Tests"))?;
        fs::write(files.solution(), "<Solution><Project Path=\"Shop.Tests/Shop.Tests.csproj\" /></Solution>\n")?;
        fs::write(files.project(), "<Project Sdk=\"Microsoft.NET.Sdk\" />\n")?;
        fs::write(files.cart_tests(), &lines)?;
        fs::write(files.linked_tests(), &lines)?;
        Ok(files)
    }

    /// Returns the solution file, `Shop.slnx`.
    pub(crate) fn solution(&self) -> PathBuf {
        self.folder.path().join("Shop.slnx")
    }

    /// Returns the project file, `Shop.Tests/Shop.Tests.csproj`.
    pub(crate) fn project(&self) -> PathBuf {
        self.folder.path().join("Shop.Tests").join("Shop.Tests.csproj")
    }

    /// Returns the file of the class `CartTests`, in the project's folder.
    pub(crate) fn cart_tests(&self) -> PathBuf {
        self.folder.path().join("Shop.Tests").join("CartTests.cs")
    }

    /// Returns the file of the class `LinkedTests`, which is outside the solution's folder.
    pub(crate) fn linked_tests(&self) -> PathBuf {
        self.outside.path().join("LinkedTests.cs")
    }

    /// Returns the file that holds `test`.
    pub(crate) fn source_of(&self, test: ShopTest) -> PathBuf {
        if test == LINKED { self.linked_tests() } else { self.cart_tests() }
    }
}

/// Returns the line of the message `kind` of a host with the fields `body` beside the number of the request, which is that of the request the host got.
pub(crate) fn host_line(kind: &str, body: &Value) -> String {
    host_line_for(FakeTestHostProgram::REQUEST, kind, body)
}

/// Returns the line as [`host_line`] does, for the request whose number is written `request`.
pub(crate) fn host_line_for(request: &str, kind: &str, body: &Value) -> String {
    let fields = body.to_string();
    let rest = fields.strip_prefix('{').unwrap_or(&fields);
    format!(r#"{{"type":"{kind}","body":{{"requestId":{request},{rest}}}"#)
}

/// Returns what a host says of `test` when it finds it, with its file among `files`.
pub(crate) fn discovered(test: ShopTest, files: &ShopFiles) -> Value {
    json!({
        "identifier": test.identifier,
        "fullyQualifiedName": test.full_name,
        "name": test.method_name,
        "namespaceName": NAMESPACE,
        "className": test.class_name,
        "methodName": test.method_name,
        "sourcePath": files.source_of(test),
        "sourceLine": test.line,
        "traits": [],
    })
}

/// Returns the lines with which a host answers a request to find tests: each of `lists` as one list of tests of the project, the last one marked as the
/// last, and that the request is done.
pub(crate) fn discovery_lines(files: &ShopFiles, lists: &[Vec<Value>]) -> Vec<String> {
    let mut lines: Vec<String> = (1..)
        .zip(lists)
        .map(|(number, tests)| {
            let body = json!({ "projectPath": files.project(), "targetFramework": "net10.0", "tests": tests, "isLast": number == lists.len() });
            host_line("testsDiscoveredNotification", &body)
        })
        .collect();
    let done = json!({ "outcome": "completed", "testProjectCount": 1, "notBuiltProjectPaths": [], "durationMilliseconds": 5 });
    lines.push(host_line("discoverTestsResponse", &done));
    lines
}

/// Returns the line that says a run of `test_count` tests begins.
pub(crate) fn run_started_line(test_count: u32) -> String {
    host_line("testRunStartedNotification", &json!({ "testCount": test_count }))
}

/// Returns the result of the test that the host knows as `identifier`: its `outcome` as the protocol names it, after 1.5 ms, with `message`.
pub(crate) fn result_of(identifier: &str, outcome: &str, message: Option<&str>) -> Value {
    json!({
        "testIdentifier": identifier,
        "outcome": outcome,
        "durationMicroseconds": 1_500,
        "message": message,
        "stackTrace": null,
        "standardOutput": null,
        "isTextCut": false,
    })
}

/// Returns the line that says the tests known as `started` began, and brings `results`.
pub(crate) fn results_line(started: &[&str], results: &[Value]) -> String {
    host_line("testResultsNotification", &json!({ "startedTestIdentifiers": started, "results": results }))
}

/// Returns the line that brings `text` for the "Tests" output, as a text of the `severity` that the protocol names.
pub(crate) fn output_line(severity: &str, text: &str) -> String {
    host_line("testOutputNotification", &json!({ "outputs": [{ "severity": severity, "text": text }] }))
}

/// Returns the line that ends a run with `outcome`, as the protocol names it.
pub(crate) fn run_response_line(outcome: &str) -> String {
    host_line("runTestsResponse", &json!({ "outcome": outcome, "missingTestCount": 0, "notBuiltProjectPaths": [], "durationMilliseconds": 40 }))
}

/// Returns the lines of a run of the four tests of `Shop` that goes as it should: `ADDS` and `COUNTS` pass, `REMOVES` fails with [`FAILURE`], `LINKED` is
/// skipped, and one text goes to the "Tests" output.
pub(crate) fn usual_run() -> Vec<String> {
    vec![
        run_started_line(4),
        results_line(
            &[ADDS.identifier, REMOVES.identifier],
            &[result_of(ADDS.identifier, "passed", None), result_of(REMOVES.identifier, "failed", Some(FAILURE))],
        ),
        output_line("information", "Shop.Tests: 4 tests"),
        results_line(
            &[COUNTS.identifier, LINKED.identifier],
            &[result_of(COUNTS.identifier, "passed", None), result_of(LINKED.identifier, "skipped", Some("Not on this system"))],
        ),
        run_response_line("completed"),
    ]
}

/// Returns every object in `value`, at any depth, that holds the text `text` as one of its values.
pub(crate) fn objects_holding<'value>(value: &'value Value, text: &str) -> Vec<&'value Value> {
    match value {
        Value::Object(fields) => {
            let mut found: Vec<&Value> = fields.values().any(|field| field.as_str() == Some(text)).then_some(value).into_iter().collect();
            found.extend(fields.values().flat_map(|field| objects_holding(field, text)));
            found
        }
        Value::Array(items) => items.iter().flat_map(|item| objects_holding(item, text)).collect(),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => Vec::new(),
    }
}

/// Returns every text in `value`, at any depth.
pub(crate) fn texts_in(value: &Value) -> Vec<&str> {
    match value {
        Value::String(text) => vec![text.as_str()],
        Value::Object(fields) => fields.values().flat_map(texts_in).collect(),
        Value::Array(items) => items.iter().flat_map(texts_in).collect(),
        Value::Null | Value::Bool(_) | Value::Number(_) => Vec::new(),
    }
}

/// The workbench of the desktop app with hosts that a [`FakeTestHostProgram`] plays, and the files of the solution `Shop`.
pub(crate) struct TestsShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The workbench.
    workbench: Workbench,
    /// The program that plays every host.
    pub(crate) host: FakeTestHostProgram,
    /// The files of the solution.
    pub(crate) files: ShopFiles,
    /// The language host of the open documents, which answers nothing.
    _language_host: FakeLanguageHost,
}

impl TestsShell {
    /// Creates the workbench with no solution open. Its test hosts find the four tests of `Shop`, and answer a request to run tests with the lines `run`.
    ///
    /// # Errors
    ///
    /// Returns why the files, the program or the workbench could not be made.
    pub(crate) fn without_solution(run: &[String]) -> Result<Self, Box<dyn Error>> {
        Self::answering(|files| discovery_lines(files, &[SHOP_TESTS.map(|test| discovered(test, files)).to_vec()]), |_| run.to_vec(), false)
    }

    /// Creates the workbench with no solution open, whose test hosts answer a request to find tests with the lines that `discovery` gives for the files of
    /// the solution, and a request to run tests with the lines that `run` gives for them. The project holds the file of `CartTests`, and the file of
    /// `LinkedTests` too when `holds_linked_file` says so.
    fn answering(
        discovery: impl FnOnce(&ShopFiles) -> Vec<String>,
        run: impl FnOnce(&ShopFiles) -> Vec<String>,
        holds_linked_file: bool,
    ) -> Result<Self, Box<dyn Error>> {
        let files = ShopFiles::write()?;
        let (project, cart_tests, linked_tests) = (files.project(), files.cart_tests(), files.linked_tests());
        let mut project_files = vec![cart_tests.as_path()];
        if holds_linked_file {
            project_files.push(linked_tests.as_path());
        }
        let host = FakeTestHostProgram::answering(&[(project.as_path(), project_files)], &discovery(&files), &run(&files))?;
        let context = TestAppContext::single();
        expect_other_threads(&context);
        let workbench = context.update(|app| Workbench::create_with_git(app, host.launch_options(), git_that_reads_nothing()))?;
        let language_host = FakeLanguageHost::default();
        context.update(|app| LanguageHost::set(app, language_host.client()));
        context.run_until_parked();
        Ok(Self { context, workbench, host, files, _language_host: language_host })
    }

    /// Creates the workbench as [`TestsShell::without_solution`] does, opens the solution as a person does, and waits until its tests are shown.
    ///
    /// # Errors
    ///
    /// Returns why the workbench could not be made, the solution did not open or its tests are not shown.
    pub(crate) fn open(run: &[String]) -> Result<Self, Box<dyn Error>> {
        Self::without_solution(run)?.with_solution_open(ADDS.full_name)
    }

    /// Creates the workbench as [`TestsShell::open`] does, with test hosts that answer a request to find tests with the lines that `discovery` gives, and
    /// waits until the list shows `shown`.
    ///
    /// # Errors
    ///
    /// Returns why the workbench could not be made, the solution did not open or `shown` is not shown.
    pub(crate) fn open_answering(discovery: impl FnOnce(&ShopFiles) -> Vec<String>, shown: &str, run: &[String]) -> Result<Self, Box<dyn Error>> {
        Self::answering(discovery, |_| run.to_vec(), false)?.with_solution_open(shown)
    }

    /// Creates the workbench as [`TestsShell::open`] does, with test hosts that answer a request to run tests with the lines that `run` gives for the files
    /// of the solution. The project also holds the file of `LinkedTests`, which is outside the solution's folder, when `holds_linked_file` says so.
    ///
    /// # Errors
    ///
    /// Returns why the workbench could not be made, the solution did not open or its tests are not shown.
    pub(crate) fn open_running(run: impl FnOnce(&ShopFiles) -> Vec<String>, holds_linked_file: bool) -> Result<Self, Box<dyn Error>> {
        let discovery = |files: &ShopFiles| discovery_lines(files, &[SHOP_TESTS.map(|test| discovered(test, files)).to_vec()]);
        Self::answering(discovery, run, holds_linked_file)?.with_solution_open(ADDS.full_name)
    }

    /// Opens the main window, makes it the active one and returns it, or `None` when it did not open.
    pub(crate) fn open_window(&self) -> Option<VisualTestContext> {
        let mut window = open_window(&self.context, &self.workbench)?;
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        Some(window)
    }

    /// Opens the solution as a person does, and waits until the list of tests shows `shown`.
    fn with_solution_open(self, shown: &str) -> Result<Self, Box<dyn Error>> {
        if self.context.read(|app| StateRegistry::read(app, TESTS)).is_none() {
            return Err(format!("the state {TESTS} is not registered").into());
        }
        let opened = open_solution_as_a_person(&self.context, &self.files.solution());
        if opened != CommandOutcome::Completed {
            return Err(format!("the solution did not open: {opened:?}").into());
        }
        wait_until_loaded(&self.context, &self.workbench);
        if !self.wait_until(|shell| shell.state(TESTS).to_string().contains(shown)) {
            return Err(format!("the tests were not found: {} with the hosts {:?}", self.state(TESTS), self.started_hosts()).into());
        }
        Ok(self)
    }

    /// Runs the command `id` with the arguments `pairs` of names and values as a person does, and lets what it started settle.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Runs the command `id` with the arguments `pairs` as an agent does for which exactly the permissions called `permissions` are on, and lets what it
    /// started settle.
    pub(crate) fn run_as_agent(&self, permissions: &[&'static str], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let names: BTreeSet<&'static str> = permissions.iter().copied().collect();
        let outcome = self.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names, |agent_app| {
                CommandDispatcher::run(CommandId::new(id), &arguments, agent_app)
            })
        });
        self.context.run_until_parked();
        outcome
    }

    /// Switches MCP and the permissions called `permissions` on, as the user does, and leaves them on: [`TestsShell::run_as_agent`] has them on only for the
    /// moment in which a command runs, while a run of tests is checked again when its turn comes, by what the user has switched on (MCPOPTIONS-041).
    pub(crate) fn switch_on(&self, permissions: &[&'static str]) {
        self.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, permissions);
        });
        self.context.run_until_parked();
    }

    /// Returns the name of every permission there is.
    pub(crate) fn every_permission(&self) -> Vec<&'static str> {
        self.context.read(|app| CommandDispatcher::permissions(app).iter().map(|permission| permission.name).collect())
    }

    /// Returns the value of the state `state`, or `null` when it is not registered.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns the registered states that show `text` somewhere.
    pub(crate) fn states_with(&self, text: &str) -> Vec<&'static str> {
        self.context.read(|app| {
            let shows_it = |id: &str| StateRegistry::read(app, id).is_some_and(|value| texts_in(&value).iter().any(|shown| shown.contains(text)));
            StateRegistry::states(app).into_iter().map(|(id, _)| id).filter(|id| shows_it(id)).collect()
        })
    }

    /// Returns the row of `test` in the list: the first object of the state that holds its fully qualified name.
    pub(crate) fn row(&self, test: ShopTest) -> Option<Value> {
        objects_holding(&self.state(TESTS), test.full_name).first().map(|row| (*row).clone())
    }

    /// Returns whether a run is going on, as the state of the run says, or `None` when it does not say.
    pub(crate) fn is_running(&self) -> Option<bool> {
        self.state(RUN).get("isRunning").and_then(Value::as_bool)
    }

    /// Returns what the build hosts and the test hosts noted so far, as [`FakeTestHostProgram::notes`] gives it.
    pub(crate) fn started_hosts(&self) -> Vec<String> {
        self.host.notes().unwrap_or_default().into_iter().filter(|note| note != "services").collect()
    }

    /// Lets the application work until `is_met` holds, and returns whether that happened in time. Timers run on as real time passes.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
        while Instant::now() < deadline {
            self.context.run_until_parked();
            if is_met(self) {
                return true;
            }
            thread::park_timeout(Duration::from_millis(5));
            self.context.executor().advance_clock(Duration::from_millis(5));
        }
        false
    }

    /// Waits until a host was asked to run tests and no run is going on any more, and returns whether that happened in time.
    pub(crate) fn wait_for_the_end_of_the_run(&self) -> bool {
        self.wait_until(|shell| shell.started_hosts().iter().any(|note| note == "test run") && shell.is_running() == Some(false))
    }

    /// Lets a few seconds pass for the application and a moment for its threads, so that what must not happen has had the time to.
    pub(crate) fn settle(&self) {
        for _ in 0..8 {
            self.context.run_until_parked();
            thread::park_timeout(Duration::from_millis(25));
            self.context.executor().advance_clock(Duration::from_millis(500));
        }
        self.context.run_until_parked();
    }
}
