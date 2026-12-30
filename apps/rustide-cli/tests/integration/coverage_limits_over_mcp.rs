//! The behavior tests of what an agent may not read of code coverage and may not do with it through MCP (COVERAGE-120 to COVERAGE-123, AGENTS.md rule 63),
//! against a real workbench in which the test plays the runs of tests. They need the folder of the collector that `build/environment.ps1` names, and start
//! nothing in it.

use std::{
    collections::BTreeMap,
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_host_protocol::{RequestId, TestsCollectedNotification};
use rustide_user_interface::{
    ClosedFolder, ClosedFolders, CommandDispatcher, DISCARD_UNSAVED_WORK, TestRunEnd, TestRunEnding, TestRunPlan, TestRuns, TestedProject,
    fixtures::{switch_agent_permissions_on, with_mcp_on},
};
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, tool_call};

/// The tools that read the results, the window and the hotspots.
const STATES: [&str; 3] = [RESULTS, WINDOW, HOTSPOTS];

/// The tool that reads the results.
const RESULTS: &str = "state_code-coverage_results";

/// The tool that reads the window.
const WINDOW: &str = "state_code-coverage_window";

/// The tool that reads the hotspots.
const HOTSPOTS: &str = "state_code-coverage_risk-hotspots";

/// The tool that reads the lines of a file.
const FILE: &str = "state_code-coverage_file";

/// What is in every name that an agent may not learn, and in no other.
const SECRET: &str = "Quark";

/// The project whose tests run.
const PROJECT: &str = "Shop/Shop.Tests/Shop.Tests.csproj";

/// The folder that the tests close to agents.
const CLOSED_FOLDER: &str = "Shop/Secret";

/// The text of every source file.
const SOURCE: &str = "class Sample\n{\n    void Run() => work();\n}\n";

/// The class that everybody may know of.
const OPEN: Measured<'static> = Measured { assembly: "Shop.Tests", class: "Shop.Tests.Cart", file: "Shop/Shop.Tests/Cart.cs" };

/// A class in the closed folder, with more parts in its namespace than any other.
const CLOSED: Measured<'static> =
    Measured { assembly: "Shop.HiddenQuark", class: "Shop.HiddenQuark.Deep.Deeper.VaultQuark", file: "Shop/Secret/VaultQuark.cs" };

/// A class of the open assembly of which one part is in the closed folder.
const PARTS: [Measured<'static>; 2] = [
    Measured { assembly: "Shop.Tests", class: "Shop.Tests.PartsQuark", file: "Shop/Shop.Tests/Parts.cs" },
    Measured { assembly: "Shop.Tests", class: "Shop.Tests.PartsQuark", file: "Shop/Secret/Parts.cs" },
];

/// A class in a file that is in the solution's folder only through a link to a folder outside.
const LINKED: Measured<'static> = Measured { assembly: "Shop.LinkedQuark", class: "Shop.LinkedQuark.LedgerQuark", file: "Shop/Linked/LedgerQuark.cs" };

/// A class in a file that a link in an open folder leads to in the closed one.
const SHORTCUT: Measured<'static> = Measured { assembly: "Shop.ShortQuark", class: "Shop.ShortQuark.VaultQuark", file: "Shop/Shortcut/VaultQuark.cs" };

/// A class with one method, whose first line ran and whose third did not, and that is over the limits of the hotspots.
#[derive(Debug, Clone, Copy)]
struct Measured<'name> {
    /// The assembly.
    assembly: &'name str,
    /// The class with its namespace.
    class: &'name str,
    /// The source file.
    file: &'name str,
}

impl Measured<'_> {
    /// Returns the method as the collector names it.
    fn method(self) -> String {
        method_of(self.class)
    }
}

/// Returns the one method of `class` as the collector names it.
fn method_of(class: &str) -> String {
    format!("System.Void {class}::Run()")
}

/// An agent with a connection of its own.
struct Agent {
    /// The connection.
    client: ChannelAutomationClient,
    /// The folders given on the command line of the program that speaks for the agent.
    folders: Vec<PathBuf>,
}

/// A real workbench with a solution, in which the test plays runs with coverage.
struct CoverageSession {
    /// The application.
    context: TestAppContext,
    /// The workbench, which lives as long as the session.
    _workbench: Workbench,
    /// A client from which each agent gets a connection.
    client: ChannelAutomationClient,
    /// The files.
    files: SolutionOnDisk,
}

impl CoverageSession {
    /// Starts the workbench and opens the solution as a person.
    ///
    /// # Errors
    ///
    /// Returns why the workbench could not be created.
    fn new() -> Result<Self, Box<dyn Error>> {
        let mut files = SolutionOnDisk::new();
        for name in [OPEN.file, CLOSED.file, PARTS[0].file, PARTS[1].file, "Shop/Secret/Unmeasured.cs", "Outside/LedgerQuark.cs"] {
            files.write(name, SOURCE);
        }
        files.link_folder("Shop/Linked", "Outside");
        files.link_folder("Shop/Shortcut", CLOSED_FOLDER);
        files.add_project("Shop.Tests", &[OPEN.file]);
        let context = TestAppContext::single();
        let host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let workbench = context.update(|app| Workbench::create_with_git(app, host, git_that_reads_nothing()))?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        let load = files.load();
        context.update(|app| workbench.solution.update(app, |service, service_context| service.open_load(load, service_context)));
        context.run_until_parked();
        Ok(Self { context, _workbench: workbench, client, files })
    }

    /// Plays the run `number`, which measures `classes`.
    ///
    /// # Panics
    ///
    /// Panics when no collector takes part or its results cannot be written, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a run without a collector must fail the test that plays it")]
    fn run_tests(&self, number: u64, classes: &[Measured<'_>]) {
        let mut results = BTreeMap::<String, BTreeMap<String, BTreeMap<&str, BTreeMap<String, Value>>>>::new();
        for measured in classes {
            let branches: Vec<Value> = (0..80).map(|place| json!({ "Line": 3, "Offset": place / 2, "Hits": place % 2 })).collect();
            let file = self.files.path(measured.file).to_string_lossy().into_owned();
            let of_file = results.entry(format!("{}.dll", measured.assembly)).or_default().entry(file).or_default();
            of_file.entry(measured.class).or_default().insert(measured.method(), json!({ "Lines": { "1": 1, "3": 0 }, "Branches": branches }));
        }
        let project = TestedProject { path: self.files.path(PROJECT), target_framework: None };
        let plan = TestRunPlan { number, build_number: None, projects: Some(vec![project]), test_count: Some(1) };
        let asked = self.context.update(|app| TestRuns::prepare(app, &plan));
        self.context.run_until_parked();
        let collectors: Vec<_> = asked.into_iter().flat_map(|(_, task)| self.context.foreground_executor().block_test(task)).collect();
        let collector = collectors.first().expect("the collector takes part, whose folder build/environment.ps1 names");
        let path = Path::new(&collector.files_folder).join("0-0-coverage.json");
        fs::create_dir_all(&collector.files_folder).and_then(|()| fs::write(&path, json!(results).to_string())).expect("the results are written");
        let collected = TestsCollectedNotification {
            request_id: RequestId::new(1),
            collector_name: collector.name.clone(),
            project_path: self.files.path(PROJECT).to_string_lossy().into_owned(),
            target_framework: "net11.0".to_owned(),
            file_paths: vec![path.to_string_lossy().into_owned()],
            messages: Vec::new(),
        };
        let end = TestRunEnd { number, ending: TestRunEnding::Completed, test_count: 1, failed_count: 0, collected: vec![collected] };
        let finishing = self.context.update(|app| TestRuns::finish(app, &end));
        self.context.run_until_parked();
        drop(finishing);
    }

    /// Closes the folder `name` to agents.
    fn close(&self, name: &str) {
        let folder = ClosedFolder::new(self.files.path(name), "This did not run. The folder is closed.").follow();
        self.context.update(|app| ClosedFolders::close(app, folder));
    }

    /// Runs the command `id` with `pairs` as a person.
    fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Returns an agent that may use the solution's folder and the folders `names`.
    fn agent(&self, names: &[&str]) -> Agent {
        Agent { client: self.client.new_connection(), folders: names.iter().map(|name| self.files.path(name)).collect() }
    }

    /// Calls the tool `name` with `arguments` as `agent`, and returns the text of the result and whether it is an error.
    fn call(&self, agent: &Agent, name: &str, arguments: &Value) -> (String, bool) {
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
        let messages = [initialize, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), tool_call(2, name, arguments)];
        let responses = mcp_session(&self.context, &agent.client, agent.folders.clone(), &messages);
        self.context.run_until_parked();
        let response = responses.last().cloned().unwrap_or_default();
        let text = response.pointer("/result/content/0/text").and_then(Value::as_str).map_or_else(|| response.to_string(), str::to_owned);
        (text, response.pointer("/result/isError").and_then(Value::as_bool).unwrap_or(true))
    }

    /// Returns the state that the tool `name` reads for `agent`.
    ///
    /// # Panics
    ///
    /// Panics when the state cannot be read, so that no test takes an error for a state in which nothing is told.
    fn state(&self, agent: &Agent, name: &str) -> Value {
        let (text, is_error) = self.call(agent, name, &json!({}));
        assert!(!is_error, "{name} cannot be read: {text}");
        serde_json::from_str(&text).unwrap_or_default()
    }

    /// Unfolds all groups, and returns everything that `agent` is told of the results: the three states, and the window with each view but the log. The times
    /// of the run are left out.
    fn everything_told(&self, agent: &Agent) -> Vec<Value> {
        self.run("code-coverage.expand-all", &[]);
        let mut told = Vec::new();
        for view in ["summary", "risk-hotspots", "coverage"] {
            self.run("code-coverage.set-view", &[("view", view)]);
            told.push(self.state(agent, WINDOW));
        }
        told.extend(STATES.map(|state| self.state(agent, state)));
        for state in &mut told {
            if let Some(fields) = state.as_object_mut() {
                fields.remove("endedAt");
            }
            // The summary has the time in a row of its own, and no share or number has a colon.
            if let Some(rows) = state.pointer_mut("/content/rows").and_then(Value::as_array_mut) {
                rows.retain(|row| !row.get("value").and_then(Value::as_str).is_some_and(|value| value.contains(':')));
            }
        }
        told
    }
}

/// Returns the names of the classes in the state `results`.
fn class_names(results: &Value) -> Vec<&str> {
    results.get("classes").and_then(Value::as_array).into_iter().flatten().filter_map(|class| class.get("name")?.as_str()).collect()
}

/// Covers COVERAGE-120, COVERAGE-121: what an agent is told while a folder is closed is what it would be told if nothing in the folder had been measured, in
/// every view, name and number.
#[test]
fn serve_mcp_when_classes_are_closed_should_answer_as_if_they_were_never_measured() {
    // Arrange
    let session = CoverageSession::new().expect("the session can be set up");
    let agent = session.agent(&[]);
    session.close(CLOSED_FOLDER);

    // Act
    session.run_tests(1, &[OPEN, CLOSED, PARTS[0], PARTS[1], SHORTCUT]);
    let with_closed = session.everything_told(&agent);
    session.run_tests(2, &[OPEN]);
    let without = session.everything_told(&agent);

    // Assert
    assert_eq!(class_names(&without[3]), [OPEN.class], "{}", without[3]);
    for (told, expected) in with_closed.iter().zip(&without) {
        assert!(!told.to_string().contains(SECRET), "{told}");
        assert_eq!(told, expected);
    }
}

/// Covers COVERAGE-120, COVERAGE-121: a folder that is closed after an agent has read the results is closed for the next reading, of each state.
#[test]
fn serve_mcp_when_a_folder_is_closed_between_two_reads_should_no_longer_tell_of_it() {
    // Arrange
    let session = CoverageSession::new().expect("the session can be set up");
    let agent = session.agent(&[]);
    session.run_tests(1, &[OPEN, CLOSED]);
    session.run("code-coverage.choose-file", &[("path", &session.files.path(CLOSED.file).to_string_lossy())]);
    let before = session.everything_told(&agent);
    let lines_before = session.state(&agent, FILE);

    // Act
    session.close(CLOSED_FOLDER);
    let after = session.everything_told(&agent);
    let lines_after = session.state(&agent, FILE);

    // Assert
    assert!(before.iter().skip(1).all(|told| told.to_string().contains(SECRET)), "{before:?}");
    assert!(after.iter().all(|told| !told.to_string().contains(SECRET)), "{after:?}");
    let line_count = |state: &Value| state.get("lines").and_then(Value::as_array).map(Vec::len);
    assert_eq!((line_count(&lines_before), line_count(&lines_after)), (Some(2), Some(0)), "{lines_after}");
}

/// Covers COVERAGE-120, COVERAGE-121: the state of a closed file does not say whether there are results for it.
#[test]
fn serve_mcp_when_the_chosen_file_is_closed_should_not_say_whether_it_was_measured() {
    // Arrange
    let session = CoverageSession::new().expect("the session can be set up");
    let agent = session.agent(&[]);
    session.run_tests(1, &[OPEN, CLOSED]);
    session.close(CLOSED_FOLDER);

    // Act
    let [measured, unmeasured] = [CLOSED.file, "Shop/Secret/Unmeasured.cs"].map(|name| {
        session.run("code-coverage.choose-file", &[("path", &session.files.path(name).to_string_lossy())]);
        let mut state = session.state(&agent, FILE);
        // The path is the one thing in which the two may differ.
        state.as_object_mut().and_then(|fields| fields.remove("path"));
        state
    });

    // Assert
    assert_eq!(measured, unmeasured);
}

/// Covers COVERAGE-120, COVERAGE-121: two agents that take turns get what each of them may know, and never what was made for the other.
#[test]
fn serve_mcp_when_two_agents_have_different_folders_should_tell_each_its_own() {
    // Arrange
    let session = CoverageSession::new().expect("the session can be set up");
    let (narrow, wide) = (session.agent(&[]), session.agent(&["Outside"]));
    session.run_tests(1, &[OPEN, LINKED]);
    session.run("code-coverage.expand-all", &[]);

    // Act
    let told: Vec<(Value, Value)> = STATES
        .into_iter()
        .cycle()
        .take(2 * STATES.len())
        .map(|state| {
            let of_narrow = session.state(&narrow, state);
            (of_narrow, session.state(&wide, state))
        })
        .collect();

    // Assert
    for (of_narrow, of_wide) in &told {
        assert!(!of_narrow.to_string().contains(SECRET), "{of_narrow}");
        assert!(of_wide.to_string().contains(SECRET), "{of_wide}");
    }
}

/// Covers COVERAGE-122, COVERAGE-123: each command answers an agent about a closed class, method or assembly with the very sentence for one that does not
/// exist, and nothing is opened.
#[test]
fn serve_mcp_when_a_command_names_something_closed_should_answer_as_if_it_did_not_exist() {
    // Arrange
    let session = CoverageSession::new().expect("the session can be set up");
    let agent = session.agent(&[]);
    session.close(CLOSED_FOLDER);
    session.run_tests(1, &[OPEN, CLOSED, PARTS[0], PARTS[1], SHORTCUT]);
    session.run("code-coverage.expand-all", &[]);
    let documents = session.state(&agent, "state_shell_documents");
    let class = |assembly: &str, name: &str| json!({ "assembly": assembly, "class": name });
    let method = |assembly: &str, name: &str| json!({ "assembly": assembly, "class": name, "method": method_of(name) });
    let mut calls = Vec::new();
    for closed in [CLOSED, PARTS[0], SHORTCUT] {
        // The unknown one differs in the class alone where the assembly is open.
        let unknown = if closed.assembly == OPEN.assembly { OPEN.assembly } else { "Shop.Absent" };
        for tool in ["command_code-coverage_open-class", "command_code-coverage_select-row"] {
            calls.push((tool, class(closed.assembly, closed.class), class(unknown, "Shop.Absent.Basket")));
        }
        for tool in ["command_code-coverage_open-method", "command_code-coverage_select-hotspot"] {
            calls.push((tool, method(closed.assembly, closed.class), method(unknown, "Shop.Absent.Basket")));
        }
    }
    for tool in ["command_code-coverage_toggle-group", "command_code-coverage_select-row", "command_code-coverage_choose-hotspots-assembly"] {
        calls.push((tool, json!({ "assembly": CLOSED.assembly }), json!({ "assembly": "Shop.Absent" })));
    }

    for (tool, of_closed, of_unknown) in calls {
        // Act
        let (closed_text, is_closed_refused) = session.call(&agent, tool, &of_closed);
        let (unknown_text, is_unknown_refused) = session.call(&agent, tool, &of_unknown);

        // Assert
        assert!(is_closed_refused && is_unknown_refused, "{tool} {of_closed}: {closed_text} / {unknown_text}");
        assert_eq!(closed_text, unknown_text, "{tool} {of_closed}");
    }
    assert_eq!(session.state(&agent, "state_shell_documents"), documents);
}

/// Covers COVERAGE-120, COVERAGE-121: a filter that only closed classes fit tells an agent no more than one that nothing fits.
#[test]
fn serve_mcp_when_a_filter_fits_only_closed_classes_should_find_nothing() {
    // Arrange
    let session = CoverageSession::new().expect("the session can be set up");
    let agent = session.agent(&[]);
    session.close(CLOSED_FOLDER);
    session.run_tests(1, &[OPEN, CLOSED, PARTS[0], PARTS[1]]);

    // Act
    let [of_closed, of_nothing] = ["VaultQuark", "Absent"].map(|text| {
        for tool in ["command_code-coverage_filter", "command_code-coverage_filter-hotspots"] {
            session.call(&agent, tool, &json!({ "text": text }));
        }
        let told = session.everything_told(&agent);
        told.into_iter().map(|state| state.to_string().replace(text, "")).collect::<Vec<_>>()
    });

    // Assert
    assert_eq!(of_closed, of_nothing);
}

/// Covers COVERAGE-026, COVERAGE-123: without Discard Unsaved Work an agent does not clear results that are there, and with it, it does.
#[test]
fn serve_mcp_when_an_agent_clears_results_should_need_the_permission() {
    // Arrange
    let session = CoverageSession::new().expect("the session can be set up");
    let agent = session.agent(&[]);
    session.run_tests(1, &[OPEN]);

    // Act
    let (refusal, is_refused) = session.call(&agent, "command_code-coverage_clear", &json!({}));
    let count_after_refusal = session.state(&agent, RESULTS)["classCount"].clone();
    session.context.update(|app| switch_agent_permissions_on(app, &[DISCARD_UNSAVED_WORK.name]));
    let (answer, is_refused_with_permission) = session.call(&agent, "command_code-coverage_clear", &json!({}));

    // Assert
    assert!(is_refused && refusal.contains(DISCARD_UNSAVED_WORK.name), "{refusal}");
    assert_eq!(count_after_refusal, json!(1));
    assert!(!is_refused_with_permission, "{answer}");
    assert_eq!(session.state(&agent, RESULTS)["classCount"], json!(0));
}

/// Covers COVERAGE-080, COVERAGE-123: an agent does not get the files with the results opened, also when nothing is closed to it, and when a person has opened
/// them it does not read there what is closed.
#[test]
fn serve_mcp_when_an_agent_opens_the_files_with_the_results_should_refuse() {
    // Arrange
    let session = CoverageSession::new().expect("the session can be set up");
    let agent = session.agent(&[]);
    session.run_tests(1, &[OPEN, CLOSED]);
    let documents = session.state(&agent, "state_shell_documents");

    // Act
    let answers = ["results", "risk-hotspots"].map(|file| session.call(&agent, &format!("command_code-coverage_open-{file}-file"), &json!({})));
    let after = session.state(&agent, "state_shell_documents");
    session.close(CLOSED_FOLDER);
    let by_a_person = ["code-coverage.open-results-file", "code-coverage.open-risk-hotspots-file"].map(|id| session.run(id, &[]));
    let opened = session.state(&agent, "state_shell_documents");

    // Assert
    assert!(answers.iter().all(|(_, is_error)| *is_error), "{answers:?}");
    assert_eq!(after, documents);
    assert_eq!(by_a_person, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(!opened.to_string().contains(SECRET), "{opened}");
}

/// Covers COVERAGE-120 with LONGSTATE-001: the parts of the list have each class that the agent may know of once, without gaps for the closed ones, and a part
/// behind the end is empty.
#[test]
fn serve_mcp_when_an_agent_reads_far_parts_should_get_only_what_is_there() {
    // Arrange
    let session = CoverageSession::new().expect("the session can be set up");
    let agent = session.agent(&[]);
    session.close(CLOSED_FOLDER);
    let names: Vec<(String, &str)> = (0..600)
        .map(|number| {
            let is_closed = number % 3 == 0;
            let name = format!("Shop.Tests.Class{number:04}{}", if is_closed { "xQuark" } else { "" });
            (name, if is_closed { CLOSED.file } else { OPEN.file })
        })
        .collect();
    let classes: Vec<Measured<'_>> = names.iter().map(|(class, file)| Measured { assembly: OPEN.assembly, class, file }).collect();
    session.run_tests(1, &classes);
    let part = |arguments: Value| {
        let (text, is_error) = session.call(&agent, RESULTS, &arguments);
        (serde_json::from_str::<Value>(&text).unwrap_or_default(), text, is_error)
    };

    // Act
    let parts = [0, 150, 300].map(|start| part(json!({ "start": start, "count": 150 })));
    let far = [400_u64, 1_000_000, u64::from(u32::MAX), u64::MAX].map(|start| part(json!({ "start": start })));
    let malformed = [json!({ "start": -1 }), json!({ "start": "many" }), json!({ "start": 1.5 })].map(part);

    // Assert
    let told: Vec<&str> = parts.iter().flat_map(|(state, _, _)| class_names(state)).collect();
    let expected: Vec<&str> = names.iter().map(|(class, _)| class.as_str()).filter(|class| !class.contains(SECRET)).collect();
    assert_eq!(told, expected);
    assert!(parts.iter().all(|(state, text, _)| state["classCount"] == json!(400) && !text.contains(SECRET)));
    assert!(far.iter().all(|(state, text, _)| class_names(state).is_empty() && !text.contains(SECRET)), "{far:?}");
    assert!(malformed.iter().all(|(_, _, is_error)| *is_error), "{malformed:?}");
}
