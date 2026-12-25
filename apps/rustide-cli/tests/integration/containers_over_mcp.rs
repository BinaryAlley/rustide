//! The behavior test of AGENTS.md rule 62 for the Containers window: an agent shows the window, reads its lists and the details of a container, and starts a
//! container once the user has allowed that, through MCP alone, against a real workbench and a fake client of a container engine (CONTAINERS-120,
//! CONTAINERS-121). No test runs a real engine or its client.

use std::{
    io::{self, BufReader},
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_cli::{CliArguments, start_headless_mcp};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_containers_window::{
    EngineLimits, container_engine_clients,
    fixtures::{FakeEngineAnswer, FakeEngineProgram, container_description, container_id, container_line, image_id, image_line},
    use_container_engine_clients,
};
use rustide_user_interface::{CommandDispatcher, fixtures::with_mcp_on};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    mcp_switch::context_with_mcp_on,
    workbench_over_mcp::{git_that_reads_nothing, mcp_session, tool_call, tool_result},
};

/// The tool that reads the left pane of the window.
const READ_WINDOW: &str = "state_containers_window";

/// The tool that reads the selected detail tab.
const READ_DETAILS: &str = "state_containers_details";

/// How long to wait for something the fake client should lead to. It only guards against a test hanging; no test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// A workbench whose Containers window reads from a fake client, and an agent connected to it.
struct Agent {
    /// The application.
    context: TestAppContext,
    /// The agent's connection.
    client: ChannelAutomationClient,
    /// The folder the agent may use; removed when the value is dropped.
    folder: TempDir,
    /// The program that stands in for the engine's client.
    engine: FakeEngineProgram,
    /// Keeps the workbench.
    _workbench: Workbench,
}

impl Agent {
    /// Creates the workbench with a fake client that lists two containers and one image and describes a container, and connects the agent.
    ///
    /// # Errors
    ///
    /// Returns why the workbench, the fake client or the folder could not be made.
    fn new() -> Result<Self, String> {
        let context = TestAppContext::single();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).map_err(|error| error.to_string())?;
        let engine = FakeEngineProgram::new().map_err(|error| error.to_string())?;
        let containers = [
            container_line(&container_id('a'), "web-shop", "sample/web-shop:1.0", "running", &[("com.docker.compose.project", "shop")]),
            container_line(&container_id('c'), "builder", "sample/build-tools:latest", "created", &[]),
        ];
        let answers = [
            ("container ls", containers.concat()),
            ("image ls", image_line(&image_id('1'), "sample/web-shop", "1.0")),
            ("container inspect", container_description(&container_id('a'))),
            ("container start", String::new()),
        ];
        for (command, output) in answers {
            engine.answer(command, FakeEngineAnswer::printing(output)).map_err(|error| error.to_string())?;
        }
        let engine_client = engine.client();
        context.update(|app| use_container_engine_clients(app, vec![engine_client], EngineLimits::default()));
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        Ok(Self { context, client, folder, engine, _workbench: workbench })
    }

    /// Calls the tool `name` with `arguments`, and returns its result and whether it is an error.
    fn call(&self, name: &str, arguments: &Value) -> (Value, bool) {
        let parameters = json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } });
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": parameters });
        let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        let messages = [initialize, initialized, tool_call(2, name, arguments)];
        let response = mcp_session(&self.context, &self.client, vec![self.folder.path().to_path_buf()], &messages);
        self.context.run_until_parked();
        tool_result(response.get(1))
    }

    /// Reads the state that the tool `name` gives until `is_met` holds for it, and returns it then, or `null` when that does not happen in time. The client
    /// runs in the background, so real time passes.
    fn read_until(&self, name: &str, is_met: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + WAIT_LIMIT;
        while Instant::now() < deadline {
            let (state, is_error) = self.call(name, &json!({}));
            if is_error {
                // A state that cannot be read now cannot be read later either.
                return Value::Null;
            }
            if is_met(&state) {
                return state;
            }
            thread::park_timeout(Duration::from_millis(5));
        }
        Value::Null
    }

    /// Reads the state that the tool `name` gives once it says that its content was read from the engine.
    fn read_when_read(&self, name: &str) -> Value {
        self.read_until(name, |state| state["status"] == "read")
    }

    /// Switches MCP and the permission whose setting is `setting` on in the options window, as only the user can, and returns whether that worked.
    fn allow(&self, setting: &str) -> bool {
        let steps: [(&'static str, &[(&str, &str)]); 6] = [
            ("tools.options", &[("page", "mcp.general")]),
            ("options.set-value", &[("setting", "mcp.enabled"), ("value", "true")]),
            ("options.accept", &[]),
            ("tools.options", &[("page", "mcp.dangerous-actions")]),
            ("options.set-value", &[("setting", setting), ("value", "true")]),
            ("options.accept", &[]),
        ];
        steps.iter().all(|(command, pairs)| {
            let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
            let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(command), &arguments, app));
            self.context.run_until_parked();
            outcome == CommandOutcome::Completed
        })
    }
}

/// Returns the text of each row of `state`, the state of the window's list or of its details.
fn texts_of<'state>(state: &'state Value, field: &str) -> Vec<&'state str> {
    state["rows"].as_array().into_iter().flatten().filter_map(|row| row[field].as_str()).collect()
}

/// Covers CONTAINERS-012, CONTAINERS-013, CONTAINERS-120, CONTAINERS-121 and AGENTS.md rules 61 and 62: what a person sees in the window and does with its
/// tabs and rows, an agent reads and does through MCP.
#[test]
fn serve_mcp_when_an_agent_uses_the_containers_window_should_let_it_read_the_lists_and_the_details() {
    // Arrange
    let agent = Agent::new().expect("the workbench can be created");

    // Act
    let (before, _) = agent.call(READ_WINDOW, &json!({}));
    let showing = agent.call("command_view_containers", &json!({}));
    let containers = agent.read_when_read(READ_WINDOW);
    let selecting = agent.call("command_containers_select-container", &json!({ "container": "web-shop" }));
    let choosing_tab = agent.call("command_containers_show-labels", &json!({}));
    let labels = agent.read_when_read(READ_DETAILS);
    let closing = agent.call("command_containers_toggle-group", &json!({ "group": "shop" }));
    let (closed, _) = agent.call(READ_WINDOW, &json!({}));
    let choosing_list = agent.call("command_containers_show-images", &json!({}));
    let images = agent.read_when_read(READ_WINDOW);

    // Assert
    assert_eq!((&before["status"], &before["rowCount"]), (&json!("not-read"), &json!(0)), "nothing is read before the window is shown: {before}");
    for (step, result) in [("show", &showing), ("select", &selecting), ("tab", &choosing_tab), ("close", &closing), ("list", &choosing_list)] {
        assert!(!result.1, "{step}: {result:?}");
    }
    assert_eq!(texts_of(&containers, "text"), ["shop", "sample/web-shop:1.0 (web-shop)", "Other Containers", "sample/build-tools:latest (builder)"]);
    assert_eq!((&labels["detailTab"], &labels["subject"]), (&json!("labels"), &json!(container_id('a'))), "labels: {labels}");
    assert_eq!(texts_of(&labels, "name"), ["com.docker.compose.project", "maintainer"]);
    assert_eq!(texts_of(&labels, "value"), Vec::<&str>::new(), "the values are kept from an agent without the permission: {labels}");
    assert_eq!(texts_of(&closed, "text"), ["shop", "Other Containers", "sample/build-tools:latest (builder)"]);
    assert_eq!((&images["listTab"], texts_of(&images, "text")), (&json!("images"), vec!["docker.io", "sample/web-shop:1.0"]), "images: {images}");
}

/// Covers CONTAINERS-061, CONTAINERS-070 and AGENTS.md rule 62: once the user has switched the permission on, an agent starts a container by its command, and
/// reads from the state how that went.
#[test]
fn serve_mcp_when_the_user_has_allowed_it_should_let_an_agent_start_a_container() {
    // Arrange
    let agent = Agent::new().expect("the workbench can be created");
    let was_allowed = agent.allow("mcp.allow-run-containers");
    let showing = agent.call("command_view_containers", &json!({}));
    let listed = agent.read_when_read(READ_WINDOW);

    // Act
    let (starting, is_error) = agent.call("command_containers_start", &json!({ "container": "builder" }));
    let ended = agent.read_until(READ_WINDOW, |state| state["operations"][0]["state"] == "done" && state["status"] == "read");

    // Assert
    assert!(was_allowed, "the user can switch the permission on");
    assert!(!showing.1 && listed != Value::Null, "showing: {showing:?}");
    assert!(!is_error, "starting: {starting}");
    assert_eq!((&starting["kind"], &starting["operation"]), (&json!("started"), &json!(1)), "starting: {starting}");
    let expected = json!({ "number": 1, "action": "containers.start", "target": "builder", "state": "done", "message": null });
    assert_eq!(ended["operations"][0], expected, "ended: {ended}");
    let calls = agent.engine.calls().expect("the runs of the fake client can be read");
    assert_eq!(calls.iter().filter(|call| call.starts_with("container start")).collect::<Vec<_>>(), [&format!("container start {}", container_id('c'))]);
}

/// Covers CONTAINERS-100, CONTAINERS-103 and MCPOPTIONS-025: what a container holds is kept from an agent until the user has switched Read Container Contents
/// on, and the page of the dangerous actions lets the user do that although no command needs the permission.
#[test]
fn serve_mcp_when_the_user_allows_reading_container_contents_should_give_an_agent_the_values_of_the_environment_and_of_the_labels() {
    // Arrange
    let agent = Agent::new().expect("the workbench can be created");
    let showing = agent.call("command_view_containers", &json!({}));
    let listed = agent.read_when_read(READ_WINDOW);
    let selecting = agent.call("command_containers_select-container", &json!({ "container": "web-shop" }));
    let kept = agent.read_when_read(READ_DETAILS);

    // Act
    let was_allowed = agent.allow("mcp.allow-read-container-contents");
    let given = agent.read_when_read(READ_DETAILS);
    let choosing_tab = agent.call("command_containers_show-labels", &json!({}));
    let labels = agent.read_when_read(READ_DETAILS);

    // Assert
    assert!(!showing.1 && !selecting.1 && !choosing_tab.1 && listed != Value::Null, "showing: {showing:?}, selecting: {selecting:?}");
    assert_eq!(texts_of(&kept, "name"), ["SHOP_NAME", "SHOP_KEY", "EMPTY"], "the names are always given: {kept}");
    assert_eq!(texts_of(&kept, "value"), Vec::<&str>::new(), "the values are kept: {kept}");
    assert!(kept["withheld"].as_str().is_some_and(|sentence| sentence.contains("Read Container Contents")), "kept: {kept}");
    assert!(was_allowed, "the user can switch the permission on");
    assert_eq!(texts_of(&given, "value"), ["Sample Shop", "sample-secret", ""], "given: {given}");
    assert_eq!(given["withheld"], Value::Null, "given: {given}");
    assert_eq!(texts_of(&labels, "value"), ["shop", "sample"], "labels: {labels}");
}

/// Covers CONTAINERS-011 for every test of this program: a workbench that a test makes names no client of a container engine, and neither does a headless
/// session that a test starts, so that no test can run the client that is installed on this computer. Only the program itself names the clients, when it
/// starts.
#[test]
fn create_and_start_headless_mcp_when_a_test_calls_them_should_name_no_container_engine_client() {
    // Arrange
    let workbench_context = TestAppContext::single();
    let (session_context, _settings) = context_with_mcp_on().expect("the settings can be read");
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let arguments = CliArguments { solution: None, allowed_folders: Vec::new(), is_attaching: false, is_keeping_unsaved_work: false };
    let (input_reader, input_writer) = io::pipe().expect("a pipe can be created");

    // Act
    let created = workbench_context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing()).map(|_| ()));
    let started = session_context.update(|app| start_headless_mcp(app, arguments, git_that_reads_nothing(), BufReader::new(input_reader), io::sink()));
    session_context.run_until_parked();

    // Assert
    assert!(created.is_ok() && started.is_ok(), "created: {created:?}, started: {started:?}");
    assert_eq!(workbench_context.read(container_engine_clients), Vec::new());
    assert_eq!(session_context.read(container_engine_clients), Vec::new());
    drop(input_writer);
}
