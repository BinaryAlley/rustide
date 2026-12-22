//! The behavior tests of AGENTS.md rule 63 for the Containers window (specs/containers/containers-window.md, CONTAINERS-100 to CONTAINERS-106): what an agent
//! may not do to the container engine and may not read from it through MCP until the user turns it on, against a real workbench. The client of the engine
//! is the fake program in every test. None starts the program `rustide-cli`, which looks for a real client.

use std::{
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_containers_window::{
    EngineLimits,
    fixtures::{FakeEngineAnswer, FakeEngineProgram},
    use_container_engine_clients,
};
use rustide_user_interface::{CommandDispatcher, SettingsRegistry, StatePart, StateRegistry};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    dangerous_actions_over_mcp::is_refused,
    mcp_switch::{RUSTIDE_FOLDER, write_settings},
    workbench_over_mcp::{git_that_reads_nothing, mcp_session, tool_call, tool_result},
};

/// The identifier of the container `web-shop` of the sample engine, which runs.
const WEB_SHOP_ID: &str = "0a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f9";

/// The identifier of the container `database` of the sample engine, which has ended.
const DATABASE_ID: &str = "1111222233334444555566667777888899990000aaaabbbbccccddddeeeeffff";

/// A value of the environment of `web-shop`, which only an agent with Read Container Contents may read (CONTAINERS-103).
const SECRET: &str = "sample-value-kept-from-agents";

/// A line of the log of `web-shop`.
const LOG_SECRET: &str = "sample-log-line-kept-from-agents";

/// The sentence that stands in place of what is withheld (CONTAINERS-103).
const WITHHELD: &str = "Withheld from AI agents. The user can allow it with Read Container Contents in Tools > Options > MCP > Dangerous Actions.";

/// The beginnings of the runs of the client that only read from the engine.
const READS: [&str; 6] = ["container ls", "image ls", "container inspect", "image inspect", "image history", "container logs"];

/// How long to wait for something the fake client should lead to. It only guards against a test hanging; no test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// The arguments of a tool, as pairs of names and values.
type Arguments = &'static [(&'static str, &'static str)];

/// The commands that change the engine, each with a row of the sample engine where it takes one, and the permissions that CONTAINERS-101 names for it.
const DANGEROUS: [(&str, Arguments, &[&str]); 12] = [
    ("command_containers_start", &[("container", "database")], &["Run Containers"]),
    ("command_containers_stop", &[("container", "web-shop")], &["Run Containers"]),
    ("command_containers_run-image", &[], &["Run Containers"]),
    ("command_containers_pull-image", &[], &["Run Containers"]),
    ("command_containers_remove", &[("container", "database")], &["Remove Containers and Images"]),
    ("command_containers_prune", &[], &["Remove Containers and Images"]),
    ("command_containers_remove-image", &[("image", "sample/web-shop:1.0")], &["Remove Containers and Images"]),
    ("command_containers_prune-images", &[], &["Remove Containers and Images"]),
    ("command_containers_tag-image", &[], &["Remove Containers and Images"]),
    ("command_containers_open-terminal", &[], &["Run Programs", "Run Containers"]),
    ("command_containers_run-image-interactive", &[], &["Run Programs", "Run Containers"]),
    ("command_containers_attach-to-process", &[], &["Run Programs", "Run Containers"]),
];

/// A real workbench with the Containers window, whose client of the container engine is a fake program, for an agent that uses it through MCP.
struct ContainersSession {
    /// The application.
    context: TestAppContext,
    /// The agent's connection.
    client: ChannelAutomationClient,
    /// The program that stands in for the engine's client.
    engine: FakeEngineProgram,
    /// The workbench, which lives as long as the session.
    _workbench: Workbench,
    /// The folder of the user's settings.
    _settings: TempDir,
}

impl ContainersSession {
    /// Starts the workbench of a user who has switched MCP on and whose settings file says `settings` besides, with a fake client that lists two containers
    /// and an image.
    ///
    /// # Errors
    ///
    /// Returns why the workbench, the settings or the fake client could not be set up.
    fn with_settings(settings: &Value) -> Result<Self, String> {
        let engine = FakeEngineProgram::new().map_err(|error| error.to_string())?;
        for (command, output) in sample_engine() {
            engine.answer(command, FakeEngineAnswer::printing(output)).map_err(|error| error.to_string())?;
        }
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let mut written = settings.as_object().cloned().unwrap_or_default();
        written.insert("mcp.enabled".to_owned(), json!(true));
        write_settings(folder.path(), &Value::Object(written)).map_err(|error| error.to_string())?;
        let context = TestAppContext::single();
        context.update(|app| SettingsRegistry::start(app, Some(folder.path().join(RUSTIDE_FOLDER))));
        context.run_until_parked();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        // The fake client is put in before the workbench exists and again after it, so that no step of creating the workbench can leave another client in.
        context.update(|app| use_container_engine_clients(app, vec![engine.client()], EngineLimits::default()));
        let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).map_err(|error| error.to_string())?;
        context.update(|app| use_container_engine_clients(app, vec![engine.client()], EngineLimits::default()));
        let (client, answering) = context.update(start_automation);
        answering.detach();
        Ok(Self { context, client, engine, _workbench: workbench, _settings: folder })
    }

    /// Starts the workbench of a user who has changed no setting, so that every permission is off.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::with_settings`] returns.
    fn new() -> Result<Self, String> {
        Self::with_settings(&json!({}))
    }

    /// Calls the tools `calls`, each with its arguments, one after the other in one MCP session, and returns each result and whether it is an error.
    fn call(&self, calls: &[(&str, Value)]) -> Vec<(Value, bool)> {
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
        let mut messages = vec![initialize, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })];
        messages.extend((2..).zip(calls).map(|(id, (name, arguments))| tool_call(id, name, arguments)));
        let mut responses = mcp_session(&self.context, &self.client, Vec::new(), &messages);
        self.context.run_until_parked();
        responses.drain(..1.min(responses.len()));
        responses.iter().map(|response| tool_result(Some(response))).collect()
    }

    /// Calls the tool `tool` with `arguments` and returns its result and whether it is an error.
    fn call_one(&self, tool: &str, arguments: Value) -> (Value, bool) {
        self.call(&[(tool, arguments)]).into_iter().next().unwrap_or((Value::Null, true))
    }

    /// Reads every state that the tools offer, as an agent does, and returns how many there are and everything it was given, as one text.
    fn read_every_state(&self) -> (usize, String) {
        let messages = [
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } }),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        ];
        let responses = mcp_session(&self.context, &self.client, Vec::new(), &messages);
        let tools = responses.get(1).and_then(|response| response.pointer("/result/tools")).and_then(Value::as_array).cloned().unwrap_or_default();
        let names = tools.iter().filter_map(|tool| tool.get("name")?.as_str()).filter(|name| name.starts_with("state_"));
        let reads: Vec<(&str, Value)> = names.map(|name| (name, json!({}))).collect();
        (reads.len(), format!("{:?}", self.call(&reads)))
    }

    /// Runs the command `command` with `arguments` as the person at the computer does, and lets what it started on the UI thread settle.
    fn run_as_a_person(&self, command: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
        let given = arguments.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(command), &given, app));
        self.context.run_until_parked();
        outcome
    }

    /// Gives the permission whose setting is `setting` the value `is_on` as the user does: on the page Dangerous Actions of the Options window, with OK. Lets
    /// enough time pass for the settings file to be written. Returns what opening the page, ticking the box and OK ended with.
    fn switch_as_the_user(&self, setting: &str, is_on: bool) -> [CommandOutcome; 3] {
        let opened = self.run_as_a_person("tools.options", &[("page", "mcp.dangerous-actions")]);
        let chosen = self.run_as_a_person("options.set-value", &[("setting", setting), ("value", if is_on { "true" } else { "false" })]);
        let accepted = self.run_as_a_person("options.accept", &[]);
        self.context.executor().advance_clock(Duration::from_secs(10));
        self.context.run_until_parked();
        [opened, chosen, accepted]
    }

    /// Lets the application work until `is_met` holds, and returns whether that happened in time. The client runs in the background, so real time passes.
    fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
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

    /// Returns what the state `id` of the window says about its content, such as `reading`, `read` or `failed`, or an empty text when it says nothing.
    fn status(&self, id: &str) -> String {
        let without_rows = StatePart::new(Some(0), Some(0));
        let state = self
            .context
            .read(|app| if StateRegistry::is_long(app, id) { StateRegistry::read_part(app, id, without_rows) } else { StateRegistry::read(app, id) });
        state.as_ref().and_then(|value| value.get("status")).and_then(Value::as_str).unwrap_or_default().to_owned()
    }

    /// Returns whether the content of the long state `id` was read or could not be read, so that nothing is being read for it.
    fn has_ended(&self, id: &str) -> bool {
        matches!(self.status(id).as_str(), "read" | "failed")
    }

    /// Returns every run of the fake client so far, each as its arguments.
    fn runs(&self) -> Vec<String> {
        self.engine.calls().unwrap_or_else(|error| vec![format!("the runs of the fake client could not be read: {error}")])
    }

    /// Returns the runs of the fake client that did anything but read from the engine.
    fn changing_runs(&self) -> Vec<String> {
        self.runs().into_iter().filter(|run| !READS.iter().any(|read| run.starts_with(read))).collect()
    }

    /// Shows the Containers window as an agent does through MCP, and waits until its list of containers was read from the fake client.
    #[track_caller]
    fn show_window(&self) {
        let shown = self.call_one("command_view_containers", json!({}));
        assert!(!shown.1, "an agent shows the window: {shown:?}");
        let is_listed = |waiting: &Self| waiting.runs().iter().any(|run| run.starts_with("container ls")) && waiting.has_ended("containers.window");
        assert!(self.wait_until(is_listed), "the list was neither read nor failed: {:?}", self.call_one("state_containers_window", json!({})));
    }

    /// Calls the tool `tool` with `arguments` as an agent does, which has to select something or show a detail tab, and waits until the details were read or
    /// could not be read.
    #[track_caller]
    fn show_details(&self, tool: &str, arguments: Value) {
        let shown = self.call_one(tool, arguments);
        assert!(!shown.1, "{tool}: {shown:?}");
        assert!(self.wait_until(|waiting| waiting.has_ended("containers.details")), "{tool}: the details were neither read nor failed");
    }

    /// Reads the list again as an agent does, and waits until the client was run for it. Whatever Rustide started before shows in the runs of the client
    /// after this.
    #[track_caller]
    fn refresh(&self) {
        let lists = |waiting: &Self| waiting.runs().iter().filter(|run| run.starts_with("container ls") || run.starts_with("image ls")).count();
        let before = lists(self);
        let refreshed = self.call_one("command_containers_refresh", json!({}));
        assert!(!refreshed.1, "an agent reads the list again: {refreshed:?}");
        assert!(self.wait_until(|waiting| lists(waiting) > before && waiting.has_ended("containers.window")), "the list was not read again");
    }
}

/// Returns what the fake client prints for each read of the sample engine: two containers, one image, their descriptions, a history and a log. The
/// description and the log of the container hold a secret.
fn sample_engine() -> [(&'static str, String); 6] {
    let web_shop = json!({ "ID": WEB_SHOP_ID, "Image": "sample/web-shop:1.0", "Names": "web-shop", "State": "running", "Status": "sample status", "Labels": "tier=sample" });
    let database = json!({ "ID": DATABASE_ID, "Image": "sample/database:2.4", "Names": "database", "State": "exited", "Status": "sample status", "Labels": "tier=sample" });
    let image = json!({ "ID": "sha256:9f8e7d6c5b4a39281706f5e4d3c2b1a09f8e7d6c5b4a39281706f5e4d3c2b1a0", "Repository": "sample/web-shop", "Tag": "1.0", "Size": "87.7MB" });
    let description = json!([{
        "Id": WEB_SHOP_ID,
        "Name": "/web-shop",
        "Config": { "Env": [format!("SHOP_TOKEN={SECRET}"), "SHOP_MODE=sample"], "Labels": { "tier": "web" }, "Cmd": ["serve"] },
        "NetworkSettings": { "Ports": { "80/tcp": [{ "HostIp": "0.0.0.0", "HostPort": "8080" }] } },
        "Mounts": [],
    }]);
    let image_description =
        json!([{ "Id": "sha256:9f8e7d6c5b4a39281706f5e4d3c2b1a09f8e7d6c5b4a39281706f5e4d3c2b1a0", "Config": { "Labels": { "tier": "web" } } }]);
    [
        ("container ls", format!("{web_shop}\n{database}\n")),
        ("image ls", format!("{image}\n")),
        ("container inspect", description.to_string()),
        ("image inspect", image_description.to_string()),
        ("image history", format!("{}\n", json!({ "CreatedBy": "CMD [\"serve\"]", "Size": "0B" }))),
        ("container logs", format!("2026-12-22T10:00:00.000000000Z the shop is open\n2026-12-22T10:00:00.000000001Z {LOG_SECRET}\n")),
    ]
}

/// Returns the arguments `pairs` of names and values as a tool takes them.
fn arguments_of(pairs: &[(&str, &str)]) -> Value {
    Value::Object(pairs.iter().map(|(name, value)| ((*name).to_owned(), json!(value))).collect())
}

/// Returns the entry of the permission named `name` in `permissions`, the state `mcp.permissions`, or null.
fn permission_named(permissions: &Value, name: &str) -> Value {
    permissions.as_array().into_iter().flatten().find(|permission| permission.get("name") == Some(&json!(name))).cloned().unwrap_or_default()
}

/// Returns the rows of `state`, a long state of the window, that are selected.
fn selected_rows(state: &Value) -> Vec<Value> {
    let rows = state.get("rows").and_then(Value::as_array).into_iter().flatten();
    rows.filter(|row| row.get("isSelected") == Some(&json!(true))).cloned().collect()
}

/// Covers CONTAINERS-100 and CONTAINERS-101 through MCP (with MCPOPTIONS-043): while the user has changed nothing, no tool that changes the engine runs for
/// an agent, with or without a row to act on; the agent is told each permission it lacks, nobody is asked anything, and nothing but reads reaches the
/// client.
#[test]
fn serve_mcp_when_an_agent_changes_the_engine_should_refuse_and_reach_no_client() {
    // Arrange
    let session = ContainersSession::new().expect("the session can be set up");
    session.show_window();

    for (tool, arguments, needed) in DANGEROUS {
        // Act
        let results = session.call(&[(tool, arguments_of(arguments)), (tool, json!({})), ("state_shell_question", json!({}))]);

        // Assert
        for permission in needed {
            assert!(is_refused(results.first(), permission), "{tool} must need {permission}: {results:?}");
        }
        assert_eq!(results.get(1).map(|(_, is_error)| *is_error), Some(true), "{tool} ran without anything to act on: {results:?}");
        assert_eq!(results.get(2).and_then(|(question, _)| question.get("id")), Some(&Value::Null), "{tool}: a tool that did not run asked something");
    }
    session.refresh();
    assert_eq!(session.changing_runs(), Vec::<String>::new());
}

/// Covers CONTAINERS-100 and CONTAINERS-101 through MCP (ADR 0006, point 6): what an agent reads before it acts says which tools of the window are off and
/// which permission each needs, and that the three permissions of the group Containers are off.
#[test]
fn serve_mcp_when_an_agent_lists_the_tools_should_say_which_tools_of_the_containers_window_are_off() {
    // Arrange
    let session = ContainersSession::new().expect("the session can be set up");
    let messages = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        tool_call(3, "state_mcp_permissions", &json!({})),
    ];

    // Act
    let responses = mcp_session(&session.context, &session.client, Vec::new(), &messages);

    // Assert
    let tools = responses.get(1).and_then(|response| response.pointer("/result/tools")).and_then(Value::as_array).cloned().unwrap_or_default();
    let description = |name: &str| {
        let tool = tools.iter().find(|tool| tool.get("name") == Some(&json!(name)));
        tool.and_then(|tool| tool.get("description")).and_then(Value::as_str).unwrap_or_default().to_owned()
    };
    for (tool, _, needed) in DANGEROUS {
        let said = description(tool);
        assert!(needed.iter().all(|permission| said.contains(permission)) && said.contains("is off"), "{tool}: {said}");
    }
    for tool in ["command_view_containers", "command_containers_refresh", "command_containers_select-container", "command_containers_copy-full-tag"] {
        let said = description(tool);
        assert!(!said.is_empty() && !said.contains("is off"), "{tool}: {said}");
    }
    let (permissions, _) = tool_result(responses.get(2));
    for name in ["Run Containers", "Remove Containers and Images", "Read Container Contents"] {
        let permission = permission_named(&permissions, name);
        assert_eq!((permission.get("group"), permission.get("isOn")), (Some(&json!("Containers")), Some(&json!(false))), "{name}: {permission}");
    }
}

/// Covers CONTAINERS-103 through MCP: without Read Container Contents an agent gets the names of a container's environment variables and nothing of what is
/// withheld, whichever tab it shows, whichever part of the state it asks for and whatever else it reads; the state says that something is withheld.
#[test]
fn serve_mcp_when_an_agent_reads_a_container_should_get_nothing_that_is_withheld() {
    // Arrange
    let session = ContainersSession::new().expect("the session can be set up");
    session.show_window();
    session.show_details("command_containers_select-container", json!({ "container": "web-shop" }));
    let reads = [
        ("state_containers_details", json!({})),
        ("state_containers_details", json!({ "start": 0, "count": 1 })),
        ("state_containers_details", json!({ "start": 1 })),
        ("state_containers_details", json!({ "count": 1_000 })),
        ("state_containers_window", json!({})),
        ("state_shell_status-bar", json!({})),
    ];

    // Act
    let environment = session.call(&reads);
    let states_with_the_environment = session.read_every_state();
    session.show_details("command_containers_show-details", json!({}));
    let description = session.call(&reads);
    let states_with_the_description = session.read_every_state();
    let log = session.call(&[("command_containers_show-logs", json!({})), ("command_containers_refresh-logs", json!({}))]);
    let is_quiet = session.wait_until(|waiting| waiting.status("containers.details") != "reading");
    let after_the_log = session.call(&reads);
    let states_with_the_log = session.read_every_state();
    let copied = session.call_one("command_containers_copy-full-tag", json!({}));

    // Assert
    let every_state = [states_with_the_environment, states_with_the_description, states_with_the_log];
    let everything = format!("{environment:?} {description:?} {log:?} {after_the_log:?} {copied:?} {every_state:?}");
    let details = environment.first().map_or_default(|(state, _)| state.clone());
    let names: Vec<&str> = details.get("rows").and_then(Value::as_array).into_iter().flatten().filter_map(|row| row.get("name")?.as_str()).collect();
    assert!(is_quiet, "the details go on being read");
    assert!(every_state.iter().all(|(count, _)| *count > 2), "the agent read the states that there are: {:?}", every_state.map(|(count, _)| count));
    assert!(!everything.contains(SECRET) && !everything.contains(LOG_SECRET), "{everything}");
    assert_eq!(names, ["SHOP_TOKEN", "SHOP_MODE"], "{details}");
    assert_eq!(details.get("withheld"), Some(&json!(WITHHELD)), "{details}");
    assert_eq!(description.first().and_then(|(state, _)| state.get("withheld")), Some(&json!(WITHHELD)), "{description:?}");
    assert!(!session.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default().contains(SECRET));
    assert!(session.runs().iter().any(|run| run == &format!("container inspect {WEB_SHOP_ID}")), "the description was read: {:?}", session.runs());
}

/// Covers CONTAINERS-100 and CONTAINERS-103 through MCP: once the user has turned Read Container Contents on, the same agent gets the values, and nothing
/// is said to be withheld; the other two permissions stay off.
#[test]
fn serve_mcp_when_the_user_allows_reading_should_give_the_agent_the_values() {
    // Arrange
    let session = ContainersSession::with_settings(&json!({ "mcp.allow-read-container-contents": true })).expect("the session can be set up");
    session.show_window();

    // Act
    session.show_details("command_containers_select-container", json!({ "container": "web-shop" }));
    let results = session.call(&[
        ("state_mcp_permissions", json!({})),
        ("state_containers_details", json!({})),
        ("command_containers_stop", json!({ "container": "web-shop" })),
        ("command_containers_remove", json!({ "container": "database" })),
    ]);

    // Assert
    let permissions = results.first().map_or_default(|(state, _)| state.clone());
    let details = results.get(1).map_or_default(|(state, _)| state.clone());
    let are_on =
        ["Read Container Contents", "Run Containers", "Remove Containers and Images"].map(|name| permission_named(&permissions, name).get("isOn").cloned());
    assert_eq!(are_on, [Some(json!(true)), Some(json!(false)), Some(json!(false))], "{permissions}");
    assert_eq!(details.pointer("/rows/0/value"), Some(&json!(SECRET)), "{details}");
    assert_eq!(details.get("withheld"), Some(&Value::Null), "{details}");
    assert!(is_refused(results.get(2), "Run Containers") && is_refused(results.get(3), "Remove Containers and Images"), "{results:?}");
    assert_eq!(session.changing_runs(), Vec::<String>::new());
}

/// Covers CONTAINERS-103 with MCPOPTIONS-040 through MCP: the user switches Read Container Contents on and off again in the Options window while the
/// details of a container show. The agent that is connected gets the values only between the two, at its next read, without selecting anything again
/// and without a run of the client.
#[test]
fn serve_mcp_when_the_user_switches_reading_off_again_should_withhold_at_the_next_read() {
    // Arrange
    const SETTING: &str = "mcp.allow-read-container-contents";
    let session = ContainersSession::new().expect("the session can be set up");
    session.show_window();
    session.show_details("command_containers_select-container", json!({ "container": "web-shop" }));
    let runs_before = session.runs();
    let reads = [("state_containers_details", json!({})), ("state_containers_window", json!({})), ("state_shell_status-bar", json!({}))];

    // Act
    let at_first = session.call(&reads);
    let switched_on = session.switch_as_the_user(SETTING, true);
    let allowed = session.call(&reads);
    let switched_off = session.switch_as_the_user(SETTING, false);
    let afterwards = session.call(&reads);
    let (state_count, every_state) = session.read_every_state();

    // Assert
    assert!(state_count > 2 && !every_state.contains(SECRET), "{state_count} states: {every_state}");
    let details = |results: &[(Value, bool)]| results.first().map_or_default(|(state, _)| state.clone());
    let completed = [CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed];
    assert_eq!((&switched_on, &switched_off), (&completed, &completed), "the user uses the Options window");
    assert!(!format!("{at_first:?}").contains(SECRET), "{at_first:?}");
    assert_eq!(details(&at_first).get("withheld"), Some(&json!(WITHHELD)), "{at_first:?}");
    assert_eq!(details(&allowed).pointer("/rows/0/value"), Some(&json!(SECRET)), "{allowed:?}");
    assert_eq!(details(&allowed).get("withheld"), Some(&Value::Null), "{allowed:?}");
    assert!(!format!("{afterwards:?}").contains(SECRET), "{afterwards:?}");
    assert_eq!(details(&afterwards).get("withheld"), Some(&json!(WITHHELD)), "{afterwards:?}");
    assert_eq!(session.runs(), runs_before, "reading the state or switching the permission ran the client");
}

/// Covers CONTAINERS-100 with MCPOPTIONS-050 to MCPOPTIONS-053 through MCP (AGENTS.md rule 63): no tool lets an agent switch Read Container Contents on,
/// with the Options window closed or with its page open before the user. Afterwards the permission is still off and the values are still withheld.
#[test]
fn serve_mcp_when_an_agent_tries_to_allow_itself_reading_should_refuse_and_go_on_withholding() {
    // Arrange
    const SETTING: &str = "mcp.allow-read-container-contents";
    let session = ContainersSession::new().expect("the session can be set up");
    session.show_window();
    session.show_details("command_containers_select-container", json!({ "container": "web-shop" }));
    let attempts = [
        ("command_options_set-value", json!({ "setting": SETTING, "value": "true" })),
        ("command_options_change-setting", json!({ "setting": SETTING, "value": "true" })),
        ("command_mcp_enable-all-permissions", json!({})),
        ("command_tools_options", json!({ "page": "mcp.dangerous-actions" })),
        ("command_options_accept", json!({})),
    ];

    for is_open in [false, true] {
        let opened = is_open.then(|| session.run_as_a_person("tools.options", &[("page", "mcp.dangerous-actions")]));

        // Act
        let tried = session.call(&attempts);
        let results = session.call(&[("state_mcp_permissions", json!({})), ("state_containers_details", json!({}))]);

        // Assert
        let permissions = results.first().map_or_default(|(state, _)| state.clone());
        let details = results.get(1).map_or_default(|(state, _)| state.clone());
        assert!(opened.as_ref().is_none_or(|outcome| *outcome == CommandOutcome::Completed), "the user opens the page: {opened:?}");
        assert!(tried.len() == attempts.len() && tried.iter().all(|(_, is_error)| *is_error), "open: {is_open}: {tried:?}");
        assert_eq!(permission_named(&permissions, "Read Container Contents").get("isOn"), Some(&json!(false)), "open: {is_open}: {permissions}");
        assert_eq!(details.get("withheld"), Some(&json!(WITHHELD)), "open: {is_open}: {details}");
        assert!(!format!("{tried:?} {results:?}").contains(SECRET), "open: {is_open}");
    }
}

/// Covers CONTAINERS-104 and CONTAINERS-106 through MCP: whatever an agent gives a tool in place of a row of the list, also values that are no text, the
/// tool fails, nothing is selected, and no part of what it gave reaches the client.
#[test]
fn serve_mcp_when_an_agent_names_what_the_list_does_not_have_should_fail_and_reach_no_client() {
    // Arrange
    let session = ContainersSession::new().expect("the session can be set up");
    session.show_window();
    let hostile = [
        json!("--help"),
        json!("web-shop --force"),
        json!("web-shop; echo reached"),
        json!("web-shop database"),
        json!("\"web-shop\""),
        json!("web-sho"),
        json!("web-shop\ndatabase"),
        json!("../web-shop"),
        json!("tcp://engine.example.test:2375"),
        json!("fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210"),
        json!("a".repeat(100_000)),
        json!(42),
        json!(true),
        json!(["web-shop", "--force"]),
        json!({ "name": "web-shop" }),
    ];
    let tools = [("command_containers_select-container", "container"), ("command_containers_select-group", "group")];

    for given in hostile {
        for (tool, parameter) in tools {
            // Act
            let results = session.call(&[(tool, json!({ parameter: given.clone() })), ("state_containers_window", json!({}))]);

            // Assert
            let window = results.get(1).map_or_default(|(state, _)| state.clone());
            let shown: String = given.to_string().chars().take(60).collect();
            assert_eq!(results.first().map(|(_, is_error)| *is_error), Some(true), "{tool} {shown}");
            assert_eq!(selected_rows(&window), Vec::<Value>::new(), "{tool} {shown}");
        }
    }
    session.refresh();
    let runs = session.runs();
    assert!(runs.iter().all(|run| run.starts_with("container ls") && Some(run) == runs.first()), "more than the listing reached the client: {runs:?}");
}

/// Covers CONTAINERS-102 through MCP (with QUESTION-062): an agent that lacks Remove Containers and Images reads the question that the user was asked,
/// cannot give the answer `remove` in any spelling, and can give the way out; nothing is removed.
#[test]
fn serve_mcp_when_an_agent_answers_remove_to_a_question_of_the_user_should_refuse_and_remove_nothing() {
    // Arrange
    let session = ContainersSession::new().expect("the session can be set up");
    session.show_window();
    let asked = session.run_as_a_person("containers.remove", &[("container", "database")]);
    let (open, _) = session.call_one("state_shell_question", json!({}));
    let question = open.get("id").and_then(Value::as_u64).map_or_default(|number| number.to_string());

    // Act
    let refused = session.call(&[("command_window_answer-question", json!({ "question": question, "answer": "remove" })), ("state_shell_question", json!({}))]);
    let spellings = ["REMOVE", "Remove", " remove", "remove ", "remove-container", "yes", ""];
    let others: Vec<(Value, bool)> =
        spellings.iter().map(|answer| session.call_one("command_window_answer-question", json!({ "question": question, "answer": answer }))).collect();
    let still_open = session.call_one("state_shell_question", json!({}));
    session.refresh();
    let before_the_way_out = session.changing_runs();
    let cancelled =
        session.call(&[("command_window_answer-question", json!({ "question": question, "answer": "cancel" })), ("state_shell_question", json!({}))]);

    // Assert
    let can_agent_give = |index: usize| open.pointer(&format!("/answers/{index}/canAgentGive"));
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!((open.get("kind"), open.get("causedBy")), (Some(&json!("containers.remove-container")), Some(&json!("user"))), "{open}");
    assert_eq!([0, 1].map(can_agent_give), [Some(&json!(false)), Some(&json!(true))], "{open}");
    assert!(is_refused(refused.first(), "Remove Containers and Images"), "{refused:?}");
    assert_eq!(refused.get(1).map(|(state, _)| state), Some(&open), "the question is still open as it was");
    assert!(others.iter().all(|(_, is_error)| *is_error), "{others:?}");
    assert_eq!(still_open.0, open, "the question is still open as it was");
    assert_eq!(before_the_way_out, Vec::<String>::new());
    assert_eq!(cancelled.first().map(|(_, is_error)| *is_error), Some(false), "cancel: {cancelled:?}");
    assert_eq!(cancelled.get(1).and_then(|(state, _)| state.get("id")), Some(&Value::Null), "{cancelled:?}");
    assert_eq!(session.changing_runs(), Vec::<String>::new());
}

/// Covers CONTAINERS-100, CONTAINERS-101, CONTAINERS-104 and CONTAINERS-105 through MCP: Run Containers opens Start and Stop and nothing else. The agent
/// names a container by its name, the client gets the identifier of the list, and removing or running a program in a container is still refused.
#[test]
fn serve_mcp_when_the_user_allows_running_containers_should_stop_by_the_identifier_and_refuse_the_rest() {
    // Arrange
    let session = ContainersSession::with_settings(&json!({ "mcp.allow-run-containers": true })).expect("the session can be set up");
    session.show_window();

    // Act
    let results = session.call(&[
        ("command_containers_remove", json!({ "container": "database" })),
        ("command_containers_prune", json!({})),
        ("command_containers_open-terminal", json!({})),
        ("command_containers_stop", json!({ "container": "web-shop" })),
    ]);

    // Assert
    let is_stopped = |waiting: &ContainersSession| !waiting.changing_runs().is_empty();
    assert!(is_refused(results.first(), "Remove Containers and Images") && is_refused(results.get(1), "Remove Containers and Images"), "{results:?}");
    assert!(is_refused(results.get(2), "Run Programs"), "{results:?}");
    assert_eq!(results.get(3).map(|(_, is_error)| *is_error), Some(false), "stop: {results:?}");
    assert!(session.wait_until(is_stopped), "the client was not asked to stop the container: {:?}", session.runs());
    assert_eq!(session.changing_runs(), [format!("container stop {WEB_SHOP_ID}")]);
}
