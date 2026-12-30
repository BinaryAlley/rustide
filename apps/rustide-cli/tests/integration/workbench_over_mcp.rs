//! The behavior tests of AGENTS.md rule 62: an agent drives the Solution Explorer with a solution that a person opened, types with
//! the completion list, answers the save prompt, navigates backward through the navigation history, saves a changed
//! file, searches in the Solution Explorer, opens a project file and reads the color of its tab, reads a tree of more than 1,000 rows in parts, and uses
//! what a feature contributed to the menus, the main toolbar and the status bar, and sees the failed build of a person, through MCP alone, against a real
//! workbench.

use std::{
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use gpui::{App, TestAppContext};
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_cli::serve_mcp;
use rustide_commands::{Command, CommandArguments, CommandId, CommandOutcome, MenuItem};
use rustide_editor_view::{LanguageSupport, register_language};
use rustide_git::{GitServiceOptions, fixtures::FakeRepositoryReader};
use rustide_language::{
    CompletionItemKind, LanguageService,
    fixtures::{CompletionItemFixture, CompletionItemOverrides, FakeLanguageService},
};
use rustide_platform::FolderWatch;
use rustide_testkit::Override;
use rustide_user_interface::{
    CommandDispatcher, GroupPlace, MenuGroup, RegistrationError, SolutionService, StateRegistry, StatusBarGroup, StatusBarItem, StatusBarSide, StatusMessage,
    ToolbarButton, ToolbarGroup, ToolbarItem, fixtures::with_mcp_on, register_menu_group, register_status_bar_group, register_toolbar_group,
};
use rustide_workspace::{
    HostLaunchOptions, SolutionFile,
    fixtures::{SolutionFileFixture, SolutionFileOverrides},
};
use serde_json::{Value, json};

use crate::dangerous_actions_over_mcp::asked_question;

/// Returns the options of a Git service whose reads never end, so that no test starts the Git of this computer or depends on its configuration.
pub(crate) fn git_that_reads_nothing() -> GitServiceOptions {
    let (watch, events, _) = FolderWatch::with_reporter();
    GitServiceOptions::new(Arc::new(FakeRepositoryReader::default())).with_folder_watch(watch, events)
}

/// Serves the MCP messages `messages` to `client` on another thread while `context` answers, and returns the
/// responses.
pub(crate) fn mcp_session(context: &TestAppContext, client: &ChannelAutomationClient, allowed_folders: Vec<PathBuf>, messages: &[Value]) -> Vec<Value> {
    let mut input = messages.iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
    input.push('\n');
    let session_client = client.clone();
    let (sender, receiver) = async_channel::bounded(1);
    context.executor().allow_parking();
    let worker = thread::spawn(move || {
        let mut output = Vec::new();
        let served = serve_mcp(input.as_bytes(), &mut output, &session_client, &allowed_folders);
        let _sent = sender.send_blocking(served.map(|()| output));
    });
    let output = context.foreground_executor().block_test(receiver.recv()).ok().and_then(Result::ok).unwrap_or_default();
    let _joined = worker.join();
    String::from_utf8_lossy(&output).lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
}

/// Returns a JSON-RPC request calling the tool `name` with `arguments`.
pub(crate) fn tool_call(id: u32, name: &str, arguments: &Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } })
}

/// Returns the parsed text of the tool result in `response`, and whether it is an error. A text that is no JSON, such as the plain sentence of a refusal, is
/// returned as a string, so that a test sees everything that the agent is told. Without a text it is null.
pub(crate) fn tool_result(response: Option<&Value>) -> (Value, bool) {
    let result = response.and_then(|value| value.get("result"));
    let text = result.and_then(|value| value.pointer("/content/0/text")).and_then(Value::as_str);
    let told = text.map_or(Value::Null, |sentence| serde_json::from_str(sentence).unwrap_or_else(|_| json!(sentence)));
    (told, result.and_then(|value| value.get("isError")).and_then(Value::as_bool).unwrap_or(true))
}

/// Returns the key of the row whose text is `text` in the Solution Explorer state `tree`.
pub(crate) fn row_key(tree: &Value, text: &str) -> Option<String> {
    tree.get("rows")?.as_array()?.iter().find(|row| row.get("text") == Some(&json!(text)))?.get("key")?.as_str().map(str::to_owned)
}

/// Opens the solution at `path` in `workbench` as a person does with File > Open, which needs no permission (ADR 0006, point 2), and waits until it has
/// loaded.
///
/// # Errors
///
/// Returns the outcome of the command when it did not open the solution.
pub(crate) fn open_solution_as_a_person(context: &TestAppContext, workbench: &Workbench, path: &Path) -> Result<(), CommandOutcome> {
    let arguments = CommandArguments::default().with("path", path.to_string_lossy());
    let outcome = context.update(|app| CommandDispatcher::run(CommandId::new("file.open-project-solution"), &arguments, app));
    if outcome != CommandOutcome::Completed {
        return Err(outcome);
    }
    wait_until_loaded(context, workbench);
    Ok(())
}

/// Opens the solution at `path` in `workbench` beside the documents that are open, as the start of Rustide does (RECENTSLN-008), and waits until it has loaded.
pub(crate) fn start_with_solution(context: &TestAppContext, workbench: &Workbench, path: &Path) {
    context.update(|app| workbench.solution.update(app, |service, solution_context| service.open(path.to_path_buf(), solution_context)));
    wait_until_loaded(context, workbench);
}

/// Waits until the solution of `workbench` has loaded: its tree exists and nothing is loading.
pub(crate) fn wait_until_loaded(context: &TestAppContext, workbench: &Workbench) {
    let is_loaded = |service: &SolutionService| service.tree().is_some() && !service.is_loading();
    if context.read(|app| is_loaded(workbench.solution.read(app))) {
        return;
    }
    let (signal, loaded) = async_channel::bounded::<()>(1);
    let _subscription = context.update(|app| {
        app.observe(&workbench.solution, move |service, observer_app| {
            if is_loaded(service.read(observer_app)) {
                signal.close();
            }
        })
    });
    context.executor().allow_parking();
    let _closed = context.foreground_executor().block_test(loaded.recv());
}

#[test]
fn serve_mcp_when_a_person_opened_a_solution_should_let_an_agent_read_and_drive_the_solution_explorer() {
    // Arrange
    let context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create_with(SolutionFileOverrides {
        solution_folders: Override::Fixed(vec![("docs".to_owned(), vec!["readme.md".to_owned()])]),
        ..SolutionFileOverrides::default()
    });
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let allowed = vec![solution_file.folder().to_path_buf()];
    let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
    let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });

    // Act
    let opened = open_solution_as_a_person(&context, &workbench, solution_file.path());
    let listing = mcp_session(
        &context,
        &client,
        allowed.clone(),
        &[initialize.clone(), initialized.clone(), json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })],
    );
    let reading =
        mcp_session(&context, &client, allowed.clone(), &[initialize.clone(), initialized.clone(), tool_call(5, "state_solution-explorer_tree", &json!({}))]);
    let (tree, _) = tool_result(reading.get(1));
    let docs = row_key(&tree, "docs").unwrap_or_default();
    let driving = mcp_session(
        &context,
        &client,
        allowed,
        &[
            initialize,
            initialized,
            tool_call(6, "command_solution-explorer_expand-node", &json!({ "node": docs })),
            tool_call(7, "state_solution-explorer_tree", &json!({})),
            tool_call(8, "command_solution-explorer_properties", &json!({})),
        ],
    );

    // Assert
    let tool_names: Vec<&str> = listing
        .get(1)
        .and_then(|response| response.pointer("/result/tools"))
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |tools| tools.iter().filter_map(|tool| tool.get("name").and_then(Value::as_str)).collect());
    assert!(tool_names.contains(&"command_solution-explorer_select-node"), "tools: {tool_names:?}");
    assert!(tool_names.contains(&"state_workspace_solution"), "tools: {tool_names:?}");
    assert_eq!(opened, Ok(()));
    assert_ne!(docs, "", "tree: {tree}");
    assert!(!tool_result(driving.get(1)).1, "expand: {:?}", driving.get(1));
    let (expanded_tree, _) = tool_result(driving.get(2));
    assert!(row_key(&expanded_tree, "readme.md").is_some(), "tree: {expanded_tree}");
    let (properties, properties_is_error) = tool_result(driving.get(3));
    assert!(properties_is_error, "a command that does nothing yet must not look like it worked: {properties}");
}

/// Covers AGENTS.md rule 63: with a solution open, an agent still cannot name a path outside its folder and the folders the server was given. Opening a file
/// needs no permission, so only the folder check refuses it.
#[test]
fn serve_mcp_when_an_agent_opens_a_file_outside_the_allowed_folders_should_refuse_the_path_and_open_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    open_solution_as_a_person(&context, &workbench, solution_file.path()).expect("the solution opens");
    let outside_folder = tempfile::tempdir().expect("a temporary folder can be made");
    let outside_file = outside_folder.path().join("Other.txt");
    fs::write(&outside_file, "not for agents\n").expect("the file can be written");
    let path = outside_file.display().to_string();
    let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
    let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    let calls = [tool_call(2, "command_file_open-file", &json!({ "path": path })), tool_call(3, "state_shell_documents", &json!({}))];

    // Act
    let responses = mcp_session(&context, &client, vec![solution_file.folder().to_path_buf()], &[&[initialize, initialized], &calls[..]].concat());

    // Assert
    assert!(tool_result(responses.get(1)).1, "a path outside the allowed folders is refused: {responses:?}");
    let refusal = responses.get(1).and_then(|response| response.pointer("/result/content/0/text")).and_then(Value::as_str).unwrap_or_default();
    assert_eq!(refusal, "This did not run. The file is outside the folders AI agents may use.");
    assert_eq!(tool_result(responses.get(2)).0.get("documents"), Some(&json!([])), "nothing opened: {responses:?}");
}

/// Returns the rows of the Solution Explorer state `tree`: the text of each, whether it matches the search, and its highlighted parts.
fn searched_rows(tree: &Value) -> Vec<(String, bool, Vec<String>)> {
    let rows = tree.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    rows.iter()
        .map(|row| {
            let text = row.get("text").and_then(Value::as_str).unwrap_or_default();
            let offset = |highlight: &Value, end: &str| highlight.get(end).and_then(Value::as_u64).and_then(|offset| usize::try_from(offset).ok());
            let part = |highlight: &Value| text.get(offset(highlight, "start")?..offset(highlight, "end")?).map(str::to_owned);
            let highlights = row.get("highlights").and_then(Value::as_array).cloned().unwrap_or_default();
            (text.to_owned(), row.get("isMatch") == Some(&json!(true)), highlights.iter().filter_map(part).collect())
        })
        .collect()
}

/// Covers SESEARCH-080, SESEARCH-081 and SESEARCH-082 through MCP (AGENTS.md rules 61 and 62).
#[test]
fn serve_mcp_when_an_agent_searches_the_solution_explorer_should_let_it_read_open_and_clear_the_results() {
    // Arrange
    let context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let files = ["Big Customer Notes.txt", "readme.md"].map(str::to_owned).to_vec();
    let solution_file = solution_fixture
        .create_with(SolutionFileOverrides { solution_folders: Override::Fixed(vec![("docs".to_owned(), files)]), ..SolutionFileOverrides::default() });
    let notes = solution_file.folder().join("Big Customer Notes.txt");
    fs::write(&notes, "notes\n").expect("the file can be written");
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let session = |messages: &[Value]| {
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
        let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        let responses = mcp_session(&context, &client, vec![solution_file.folder().to_path_buf()], &[&[initialize, initialized], messages].concat());
        context.run_until_parked();
        responses
    };
    let read_tree = || tool_result(session(&[tool_call(2, "state_solution-explorer_tree", &json!({}))]).get(1)).0;
    open_solution_as_a_person(&context, &workbench, solution_file.path()).expect("the solution opens");
    let full_tree = read_tree();

    // Act
    let searching = session(&[tool_call(2, "command_solution-explorer_search-for", &json!({ "text": "customer" }))]);
    let results = read_tree();
    let opening =
        session(&[tool_call(2, "command_solution-explorer_open", &json!({ "node": row_key(&results, "Big Customer Notes.txt").unwrap_or_default() }))]);
    let documents = tool_result(session(&[tool_call(2, "state_shell_documents", &json!({}))]).get(1)).0;
    let clearing = session(&[tool_call(2, "command_solution-explorer_clear-search", &json!({}))]);
    let cleared = read_tree();

    // Assert
    for (case, responses) in [("search", &searching), ("open", &opening), ("clear", &clearing)] {
        assert!(!tool_result(responses.get(1)).1, "{case}: {responses:?}");
    }
    let rows = searched_rows(&results);
    let solution_row = searched_rows(&full_tree).into_iter().next().unwrap_or_default();
    let expected = [solution_row, ("docs".to_owned(), false, vec![]), ("Big Customer Notes.txt".to_owned(), true, vec!["Customer".to_owned()])];
    assert_eq!(rows, expected, "results: {results}");
    assert_eq!(results.pointer("/search/resultsFor"), Some(&json!("customer")), "results: {results}");
    assert_eq!(results.pointer("/search/status"), Some(&json!("finished")), "results: {results}");
    assert_eq!(results.pointer("/search/matchCount"), Some(&json!(1)), "results: {results}");
    assert_eq!(documents.get("active"), Some(&json!(notes.display().to_string())), "documents: {documents}");
    assert_eq!(cleared.pointer("/search/resultsFor"), Some(&Value::Null), "cleared: {cleared}");
    let texts = |tree: &Value| searched_rows(tree).into_iter().map(|(text, _, _)| text).collect::<Vec<_>>();
    assert!(texts(&cleared).ends_with(&["docs".to_owned(), "Big Customer Notes.txt".to_owned(), "readme.md".to_owned()]), "cleared: {cleared}");
    assert_eq!(texts(&full_tree).len() + 2, texts(&cleared).len(), "only docs was expanded, to show the selected file: {cleared}");
}

/// Covers SETOOL-020, SESEARCH-071, SESEARCH-080 and SESEARCH-081 through MCP (AGENTS.md rules 61 and 62).
#[test]
fn serve_mcp_when_an_agent_goes_back_forward_and_home_should_let_it_read_where_it_can_go() {
    // Arrange
    let context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let folders = vec![("docs".to_owned(), ["Customer Notes.txt", "readme.md"].map(str::to_owned).to_vec())];
    let solution_file = solution_fixture.create_with(SolutionFileOverrides { solution_folders: Override::Fixed(folders), ..SolutionFileOverrides::default() });
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let call = |name: &str, arguments: &Value| {
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
        let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        let messages = [initialize, initialized, tool_call(2, name, arguments)];
        let result = tool_result(mcp_session(&context, &client, vec![solution_file.folder().to_path_buf()], &messages).get(1));
        context.run_until_parked();
        result
    };
    open_solution_as_a_person(&context, &workbench, solution_file.path()).expect("the solution opens");
    let (full_tree, customer) = (json!({ "kind": "fullTree" }), json!({ "kind": "search", "text": "customer" }));
    let steps = [
        ("command_solution-explorer_back", json!({}), false, None, (Value::Null, Value::Null)),
        ("command_solution-explorer_home", json!({}), false, None, (Value::Null, Value::Null)),
        ("command_solution-explorer_search-for", json!({ "text": "customer" }), true, Some("customer"), (full_tree.clone(), Value::Null)),
        ("command_solution-explorer_search-within-external-items", json!({}), true, Some("customer"), (full_tree.clone(), Value::Null)),
        ("command_solution-explorer_forward", json!({}), false, Some("customer"), (full_tree.clone(), Value::Null)),
        ("command_solution-explorer_home", json!({}), true, None, (customer.clone(), Value::Null)),
        ("command_solution-explorer_back", json!({}), true, Some("customer"), (full_tree.clone(), full_tree.clone())),
        ("command_solution-explorer_back", json!({}), true, None, (Value::Null, customer)),
        ("command_solution-explorer_forward", json!({}), true, Some("customer"), (full_tree.clone(), full_tree)),
    ];

    for (step, (tool, arguments, has_run, results_for, places)) in steps.into_iter().enumerate() {
        // Act
        let (result, is_error) = call(tool, &arguments);

        // Assert
        let (tree, _) = call("state_solution-explorer_tree", &json!({}));
        let is_enabled = |command: &str| entry_of(tree.get("toolbar").unwrap_or(&Value::Null), command).get("isEnabled").cloned();
        assert_eq!(is_error, !has_run, "step {step}, {tool}: {result}");
        assert_eq!(tree.pointer("/search/resultsFor"), Some(&json!(results_for)), "step {step}, {tool}: {tree}");
        assert_eq!((tree.pointer("/search/back"), tree.pointer("/search/forward")), (Some(&places.0), Some(&places.1)), "step {step}, {tool}: {tree}");
        assert_eq!(is_enabled("solution-explorer.back"), (step >= 2).then(|| json!(!places.0.is_null())), "step {step}, {tool}: {tree}");
        assert_eq!(is_enabled("solution-explorer.forward"), (step >= 2).then(|| json!(!places.1.is_null())), "step {step}, {tool}: {tree}");
        assert_eq!(is_enabled("solution-explorer.home"), (step >= 2).then(|| json!(true)), "step {step}, {tool}: {tree}");
        assert_eq!(tree.pointer("/search/options/1/isOn"), Some(&json!(step >= 3)), "step {step}, {tool}: {tree}");
    }
}

/// Covers SENEST-005, SENEST-006 and SETOOL-009 through MCP (AGENTS.md rules 61 and 62).
#[test]
fn serve_mcp_when_an_agent_chooses_the_file_nesting_should_let_it_read_whether_it_is_on_and_its_set() {
    // Arrange
    let context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let call = |name: &str, arguments: &Value| {
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
        let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        let messages = [initialize, initialized, tool_call(2, name, arguments)];
        let result = tool_result(mcp_session(&context, &client, vec![solution_file.folder().to_path_buf()], &messages).get(1));
        context.run_until_parked();
        result
    };
    open_solution_as_a_person(&context, &workbench, solution_file.path()).expect("the solution opens");
    let select_set = "command_solution-explorer_select-file-nesting-set";
    // Each step: the tool, its arguments, whether it runs, and whether nesting is on and which set is chosen after it.
    let steps = [
        (select_set, json!({ "set": "web" }), true, true, "Web"),
        ("command_solution-explorer_file-nesting", json!({}), true, false, "Web"),
        (select_set, json!({ "set": "default" }), false, false, "Web"),
        ("command_solution-explorer_file-nesting", json!({}), true, true, "Web"),
        (select_set, json!({ "set": "everything" }), false, true, "Web"),
        (select_set, json!({ "set": "default" }), true, true, "Default"),
    ];

    for (step, (tool, arguments, has_run, is_on, set)) in steps.into_iter().enumerate() {
        // Act
        let (result, is_error) = call(tool, &arguments);

        // Assert
        let (tree, _) = call("state_solution-explorer_tree", &json!({}));
        let button = entry_of(tree.get("toolbar").unwrap_or(&Value::Null), "solution-explorer.file-nesting");
        assert_eq!(is_error, !has_run, "step {step}, {tool}: {result}");
        assert_eq!(button.get("isChecked"), Some(&json!(is_on)), "step {step}, {tool}: {button}");
        assert_eq!(button.pointer("/dropDown/rows/0/label"), Some(&json!(format!("Active Settings: {set}"))), "step {step}, {tool}: {button}");
    }
}

/// Covers SETREE-034 and DOCWELL-041 through MCP (AGENTS.md rules 61 and 62).
#[test]
fn serve_mcp_when_an_agent_edits_a_project_file_should_open_it_and_let_it_read_the_color_of_its_tab() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let (solution, project) = (folder.path().join("Sample.slnx"), folder.path().join("App.csproj"));
    fs::write(&project, "<Project />\n").expect("the project file can be written");
    fs::write(&solution, "<Solution><Project Path=\"App.csproj\" /></Solution>").expect("the solution file can be written");
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let call = |name: &str, arguments: &Value| {
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
        let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        let messages = [initialize, initialized, tool_call(2, name, arguments)];
        let result = tool_result(mcp_session(&context, &client, vec![folder.path().to_path_buf()], &messages).get(1));
        context.run_until_parked();
        result
    };
    open_solution_as_a_person(&context, &workbench, &solution).expect("the solution opens");
    let (tree, _) = call("state_solution-explorer_tree", &json!({}));
    let node = tree.pointer("/rows/1/key").cloned().unwrap_or_default();

    // Act
    let (editing, is_error) = call("command_solution-explorer_edit-project-file", &json!({ "node": node }));

    // Assert
    let (documents, _) = call("state_shell_documents", &json!({}));
    assert!(!is_error, "opening a text document needs no permission: {editing}");
    assert_eq!(documents.get("active"), Some(&json!(project.display().to_string())), "documents: {documents}");
    assert_eq!(documents.pointer("/documents/0/state/text"), Some(&json!("<Project />\n")), "documents: {documents}");
    assert_eq!(documents.pointer("/documents/0/tabColor"), Some(&json!("lavender")), "documents: {documents}");
}

/// Covers SETREE-036 and SETREE-011 through MCP (AGENTS.md rules 61 and 62).
#[test]
fn serve_mcp_when_an_agent_expands_all_descendants_should_let_it_read_everything_below_the_node() {
    // Arrange
    let context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let folders = ["docs", "notes"].map(|name| (name.to_owned(), vec![format!("{name}.md")])).to_vec();
    let solution_file = solution_fixture.create_with(SolutionFileOverrides { solution_folders: Override::Fixed(folders), ..SolutionFileOverrides::default() });
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let call = |name: &str, arguments: &Value| {
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
        let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        let messages = [initialize, initialized, tool_call(2, name, arguments)];
        let result = tool_result(mcp_session(&context, &client, vec![solution_file.folder().to_path_buf()], &messages).get(1));
        context.run_until_parked();
        result
    };
    open_solution_as_a_person(&context, &workbench, solution_file.path()).expect("the solution opens");
    let (tree, _) = call("state_solution-explorer_tree", &json!({}));
    let solution = tree.pointer("/rows/0/key").cloned().unwrap_or_default();

    // Act
    let (expanding, is_error) = call("command_solution-explorer_expand-all-descendants", &json!({ "node": solution }));
    let (expanded, _) = call("state_solution-explorer_tree", &json!({}));
    let (collapsing, is_refused) = call("command_solution-explorer_collapse-node", &json!({ "node": solution }));

    // Assert
    assert!(!is_error, "expanding needs no permission: {expanding}");
    assert_eq!(expanded.get("isExpandingDescendants"), Some(&json!(false)), "tree: {expanded}");
    assert!(["docs.md", "notes.md"].iter().all(|file| row_key(&expanded, file).is_some()), "tree: {expanded}");
    assert!(is_refused, "the solution is always expanded: {collapsing}");
}

/// Returns the state of the document at `path` in the documents state `documents`.
fn document_state<'state>(documents: &'state Value, path: &str) -> Option<&'state Value> {
    documents.get("documents")?.as_array()?.iter().find(|document| document.get("path") == Some(&json!(path)))?.get("state")
}

/// Registers a language service for C# files that offers the locals `names` everywhere.
fn offer_locals_in_csharp(context: &TestAppContext, names: &[&str]) {
    let mut item_fixture = CompletionItemFixture::default();
    let offered = names
        .iter()
        .map(|name| {
            item_fixture.create_with(CompletionItemOverrides {
                display_text: Override::Fixed((*name).to_owned()),
                kind: Override::Fixed(CompletionItemKind::LocalOrParameter),
                is_from_unimported_namespace: Override::Fixed(false),
                is_preselected: Override::Fixed(false),
                ..CompletionItemOverrides::default()
            })
        })
        .collect();
    let service = Arc::new(FakeLanguageService::default());
    service.offer_completions(offered);
    let registered: Arc<dyn LanguageService> = service;
    context.update(|app| {
        register_language(
            app,
            LanguageSupport {
                can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                structure_provider: None,
                line_comment: None,
                classifier: None,
                language_service: Some(registered),
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
    });
}

/// Returns the texts of the items of the completion list `list`, as automation reads it.
fn item_texts(list: &Value) -> Vec<&str> {
    list.get("items")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |shown| shown.iter().filter_map(|item| item.get("text").and_then(Value::as_str)).collect())
}

/// Covers COMPLETION-001, COMPLETION-060 and COMPLETION-066 through MCP (AGENTS.md rules 61 and 62).
#[test]
fn serve_mcp_when_an_agent_types_in_a_csharp_file_should_let_it_read_and_commit_the_completion_list() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let file = folder.path().join("Garden.cs");
    fs::write(&file, "class Garden\n{\n    void Grow()\n    {\n        \n    }\n}\n").expect("the file can be written");
    let caret = "class Garden\n{\n    void Grow()\n    {\n        ".len();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let _workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    offer_locals_in_csharp(&context, &["plot", "plots", "Plant"]);
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let allowed = vec![folder.path().to_path_buf()];
    let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
    let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    let path = file.display().to_string();

    // Act
    let typing = mcp_session(
        &context,
        &client,
        allowed.clone(),
        &[
            initialize.clone(),
            initialized.clone(),
            tool_call(2, "command_file_open-file", &json!({ "path": path })),
            tool_call(3, "command_editor_set-selection", &json!({ "anchor": caret.to_string() })),
            tool_call(4, "command_editor_insert-text", &json!({ "text": "p" })),
            tool_call(5, "command_editor_insert-text", &json!({ "text": "l" })),
        ],
    );
    context.run_until_parked();
    let committing = mcp_session(
        &context,
        &client,
        allowed,
        &[
            initialize,
            initialized,
            tool_call(6, "state_shell_documents", &json!({})),
            tool_call(7, "command_completion_select-next", &json!({})),
            tool_call(8, "command_completion_commit", &json!({})),
            tool_call(9, "state_shell_documents", &json!({})),
        ],
    );

    // Assert
    assert!(typing.iter().skip(1).all(|response| !tool_result(Some(response)).1), "typing: {typing:?}");
    let (before, _) = tool_result(committing.get(1));
    let list = document_state(&before, &path).and_then(|state| state.get("completionList")).cloned().unwrap_or(Value::Null);
    assert_eq!(item_texts(&list), ["plot", "plots", "Plant"], "the list the agent reads: {list}");
    assert!(!tool_result(committing.get(2)).1 && !tool_result(committing.get(3)).1, "select and commit: {committing:?}");
    let (after, _) = tool_result(committing.get(4));
    let state = document_state(&after, &path).cloned().unwrap_or(Value::Null);
    assert_eq!(state.get("completionList"), Some(&Value::Null), "the list closed");
    assert!(state.get("text").and_then(Value::as_str).is_some_and(|text| text.contains("        plots\n")), "the item was written: {state}");
}

/// Covers EDITOR-081, EDITOR-121, QUESTION-001, QUESTION-060, QUESTION-061 and QUESTION-064 through MCP (AGENTS.md rules 61 and 62).
#[test]
fn serve_mcp_when_an_agent_closes_a_changed_document_should_let_it_read_and_answer_the_save_prompt() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let file = folder.path().join("Notes.txt");
    fs::write(&file, "first line\n").expect("the file can be written");
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let _workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let allowed = vec![folder.path().to_path_buf()];
    let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
    let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    let path = file.display().to_string();
    let call = |calls: &[Value]| {
        let messages: Vec<Value> = [&initialize, &initialized].into_iter().chain(calls).cloned().collect();
        let responses = mcp_session(&context, &client, allowed.clone(), &messages);
        context.run_until_parked();
        responses
    };
    let changing = call(&[
        tool_call(2, "command_file_open-file", &json!({ "path": path })),
        tool_call(3, "command_editor_set-selection", &json!({ "anchor": "0" })),
        tool_call(4, "command_editor_insert-text", &json!({ "text": "changed " })),
        tool_call(5, "state_shell_documents", &json!({})),
    ]);

    // Act
    let closing = call(&[tool_call(6, "command_window_close-document", &json!({ "path": path })), tool_call(7, "state_shell_question", &json!({}))]);
    let question = asked_question(Some(&tool_result(closing.get(1)))).expect("the result of closing names the question");
    let replying = call(&[
        tool_call(8, "command_window_answer-question", &json!({ "question": question, "answer": "save" })),
        tool_call(9, "state_shell_question", &json!({})),
    ]);
    let closed = call(&[tool_call(10, "state_shell_documents", &json!({}))]);

    // Assert
    assert!(changing.iter().skip(1).all(|response| !tool_result(Some(response)).1), "changing: {changing:?}");
    let (changed, _) = tool_result(changing.get(4));
    let is_changed = changed
        .get("documents")
        .and_then(Value::as_array)
        .is_some_and(|open| open.iter().any(|document| document.get("path") == Some(&json!(path)) && document.get("isDirty") == Some(&json!(true))));
    assert!(is_changed, "the document has unsaved changes before it is closed: {changed}");
    let (prompt, prompt_is_error) = tool_result(closing.get(2));
    assert!(!prompt_is_error, "the agent reads the prompt: {:?}", closing.get(2));
    assert_eq!(prompt.pointer("/items/0/path"), Some(&json!(path)), "the prompt lists the changed document: {prompt}");
    assert_eq!(prompt.pointer("/items/0/text"), Some(&json!("Notes.txt*")), "{prompt}");
    assert_eq!(prompt.get("id").map(Value::to_string), Some(question), "{prompt}");
    assert_eq!(tool_result(replying.get(1)).0.get("kind"), Some(&json!("completed")), "answer: {:?}", replying.get(1));
    let (documents, _) = tool_result(closed.get(1));
    let is_closed =
        documents.get("documents").and_then(Value::as_array).is_some_and(|open| open.iter().all(|document| document.get("path") != Some(&json!(path))));
    assert!(is_closed, "the document closed: {documents}");
    let (after, after_is_error) = tool_result(replying.get(2));
    assert_eq!((after.get("id"), after_is_error), (Some(&Value::Null), false), "the prompt is gone");
    assert_eq!(fs::read_to_string(&file).ok().as_deref(), Some("changed first line\n"), "Save writes the changes");
}

/// Covers NAVHIST-040 and NAVHIST-041 through MCP (AGENTS.md rules 61 and 62).
#[test]
fn serve_mcp_when_an_agent_opens_two_files_should_let_it_navigate_backward_and_read_the_history() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let first = folder.path().join("First.txt");
    let second = folder.path().join("Second.txt");
    fs::write(&first, "first file\n").expect("the file can be written");
    fs::write(&second, "second file\n").expect("the file can be written");
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let _workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let allowed = vec![folder.path().to_path_buf()];
    let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
    let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    let first_path = first.display().to_string();
    let opening = mcp_session(
        &context,
        &client,
        allowed.clone(),
        &[
            initialize.clone(),
            initialized.clone(),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
            tool_call(3, "command_file_open-file", &json!({ "path": first_path })),
            tool_call(4, "command_file_open-file", &json!({ "path": second.display().to_string() })),
        ],
    );
    context.run_until_parked();

    // Act
    let navigating = mcp_session(
        &context,
        &client,
        allowed,
        &[
            initialize,
            initialized,
            tool_call(5, "command_view_navigate-backward", &json!({})),
            tool_call(6, "state_shell_navigation-history", &json!({})),
            tool_call(7, "state_shell_documents", &json!({})),
        ],
    );

    // Assert
    let listed = opening.get(1).and_then(|response| response.pointer("/result/tools")).map_or_else(String::new, Value::to_string);
    for name in
        ["command_view_navigate-backward", "command_view_navigate-forward", "command_view_choose-from-navigation-history", "state_shell_navigation-history"]
    {
        assert!(listed.contains(&format!("\"{name}\"")), "{name} is listed: {listed}");
    }
    assert!(opening.iter().skip(2).all(|response| !tool_result(Some(response)).1), "opening: {opening:?}");
    assert!(!tool_result(navigating.get(1)).1, "navigate backward: {:?}", navigating.get(1));
    let (history, history_is_error) = tool_result(navigating.get(2));
    assert!(!history_is_error, "the agent reads the history: {:?}", navigating.get(2));
    let texts: Vec<&str> = history
        .get("rows")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |rows| rows.iter().filter_map(|row| row.get("text").and_then(Value::as_str)).collect());
    assert_eq!(texts, ["Second.txt: second file", "First.txt: first file"], "history: {history}");
    assert_eq!(history.pointer("/rows/1/isCurrent"), Some(&json!(true)), "history: {history}");
    assert_eq!(history.get("canNavigateBackward"), Some(&json!(false)));
    assert_eq!(history.get("canNavigateForward"), Some(&json!(true)));
    let (documents, _) = tool_result(navigating.get(3));
    assert_eq!(documents.get("active"), Some(&json!(first_path)), "documents: {documents}");
}

/// Returns the entry that runs `command` in `entries`, a list of toolbar buttons or menu rows.
pub(crate) fn entry_of(entries: &Value, command: &str) -> Value {
    entries.as_array().and_then(|all| all.iter().find(|entry| entry.get("command") == Some(&json!(command)))).cloned().unwrap_or_default()
}

/// Returns the label of the File menu's Save row in the menus state `menus`, and whether the row is enabled.
fn save_row(menus: &Value) -> (Option<String>, Option<bool>) {
    let row = entry_of(menus.pointer("/0/rows").unwrap_or(&Value::Null), "file.save");
    (row.get("label").and_then(Value::as_str).map(str::to_owned), row.get("isEnabled").and_then(Value::as_bool))
}

/// Covers FILECMD-004, FILECMD-010, FILECMD-025, FILECMD-040 and FILECMD-041 through MCP (AGENTS.md rules 61 and 62).
#[test]
fn serve_mcp_when_an_agent_changes_a_file_should_let_it_read_that_save_is_enabled_and_save_it() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let file = folder.path().join("Notes.txt");
    fs::write(&file, "first line\n").expect("the file can be written");
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let _workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let allowed = vec![folder.path().to_path_buf()];
    let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
    let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    let session = |messages: &[Value]| {
        let all: Vec<Value> = [initialize.clone(), initialized.clone()].into_iter().chain(messages.iter().cloned()).collect();
        let responses = mcp_session(&context, &client, allowed.clone(), &all);
        context.run_until_parked();
        responses
    };
    let path = file.display().to_string();

    // Act
    let nothing_open = session(&[
        tool_call(2, "command_file_save", &json!({})),
        tool_call(3, "command_file_new-project", &json!({})),
        tool_call(4, "state_shell_menus", &json!({})),
    ]);
    let opening = session(&[tool_call(5, "command_file_open-file", &json!({ "path": path }))]);
    let changing = session(&[
        tool_call(6, "command_editor_insert-text", &json!({ "text": "changed " })),
        tool_call(7, "state_shell_toolbar", &json!({})),
        tool_call(8, "state_shell_menus", &json!({})),
    ]);
    let saving = session(&[tool_call(9, "command_file_save", &json!({}))]);
    let reading = session(&[tool_call(10, "state_shell_documents", &json!({}))]);

    // Assert
    assert!(tool_result(nothing_open.get(1)).1, "a disabled save must not look like it worked: {nothing_open:?}");
    assert!(tool_result(nothing_open.get(2)).1, "New Project does nothing yet and says so: {nothing_open:?}");
    assert_eq!(save_row(&tool_result(nothing_open.get(3)).0), (Some("Save Selected Items".to_owned()), Some(false)));
    assert!(!tool_result(opening.get(1)).1 && !tool_result(changing.get(1)).1, "open and change: {opening:?} {changing:?}");
    let (toolbar, _) = tool_result(changing.get(2));
    let button = entry_of(&toolbar, "file.save");
    assert_eq!(button.get("isEnabled"), Some(&json!(true)), "toolbar: {toolbar}");
    assert_eq!(button.get("tooltip"), Some(&json!("Save Notes.txt (Ctrl+S)")), "toolbar: {toolbar}");
    assert_eq!(save_row(&tool_result(changing.get(3)).0), (Some("Save Notes.txt".to_owned()), Some(true)));
    assert!(!tool_result(saving.get(1)).1, "save: {saving:?}");
    let (documents, _) = tool_result(reading.get(1));
    assert_eq!(documents.pointer("/documents/0/isDirty"), Some(&json!(false)), "documents: {documents}");
    assert_eq!(fs::read_to_string(&file).ok().as_deref(), Some("changed first line\n"));
}

/// Returns the rows of the menu or submenu `label` in `entries`, the menus or the rows of one, or null when there is none.
fn rows_of(entries: &Value, label: &str) -> Value {
    entries.as_array().into_iter().flatten().find(|entry| entry["label"] == label).map_or(Value::Null, |entry| entry["rows"].clone())
}

/// Returns `state`, the menus or a part of them, with Quick Find and Quick Replace disabled.
fn without_quick_find(state: Value) -> Value {
    match state {
        Value::Array(entries) => entries.into_iter().map(without_quick_find).collect(),
        Value::Object(fields) => {
            let is_quick_find = fields.values().any(|value| matches!(value.as_str(), Some("edit.quick-find" | "edit.quick-replace")));
            let change =
                |(name, value): (String, Value)| if is_quick_find && name == "isEnabled" { (name, json!(false)) } else { (name, without_quick_find(value)) };
            Value::Object(fields.into_iter().map(change).collect())
        }
        plain @ (Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_)) => plain,
    }
}

/// Covers MENUBAR-021, MENUBAR-030, MENUBAR-052 and MENUBAR-054 through MCP (AGENTS.md rules 61 and 62): an agent reads the rows that a person sees, is told
/// why the command of a row that is left out does nothing, and hides a toolbar.
#[test]
fn serve_mcp_when_nothing_is_open_should_let_an_agent_read_the_rows_that_are_left_and_hide_a_toolbar() {
    // Arrange
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let _workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let seen = context.read(|app| StateRegistry::read(app, "shell.menus")).unwrap_or_default();
    let empty = json!({});

    // Act
    let responses = mcp_session(
        &context,
        &client,
        Vec::new(),
        &[
            tool_call(1, "state_shell_menus", &empty),
            tool_call(2, "command_edit_duplicate", &empty),
            tool_call(3, "command_view_toolbar-standard", &empty),
            tool_call(4, "state_shell_menus", &empty),
        ],
    );

    // Assert
    let [before, duplicating, hiding, after] = [0, 1, 2, 3].map(|index| tool_result(responses.get(index)));
    let standard = |menus: &Value| entry_of(&rows_of(&rows_of(menus, "View"), "Toolbars"), "view.toolbar-standard")["isChecked"].clone();
    // With no text open, these two begin a search in files, which is the user's alone.
    let find_rows =
        ["edit.quick-find", "edit.quick-replace"].map(|id| entry_of(&rows_of(&rows_of(&seen, "Edit"), "Find and Replace"), id)["isEnabled"].clone());
    assert_eq!(find_rows, [json!(true), json!(true)], "a person can search in files");
    assert_eq!(before, (without_quick_find(seen), false), "the agent reads what a person sees, but for the two rows that it cannot run");
    assert_eq!(rows_of(&rows_of(&before.0, "File"), "Add"), Value::Null, "no solution is open");
    assert_eq!(entry_of(&rows_of(&before.0, "Edit"), "edit.duplicate"), Value::Null, "no document is open");
    let reason = duplicating.0.get("message").and_then(Value::as_str).unwrap_or_default();
    assert!(duplicating.1 && !reason.is_empty(), "{duplicating:?}");
    assert!(!hiding.1, "{hiding:?}");
    assert_eq!((standard(&before.0), standard(&after.0)), (json!(true), json!(false)));
}

/// A running Rustide with a solution of more than 1,000 files open in it, for an agent that reads the Solution Explorer in parts.
struct LongSolution {
    /// The application.
    context: TestAppContext,
    /// The connection to the running Rustide.
    client: ChannelAutomationClient,
    /// The open solution.
    solution_file: SolutionFile,
    /// The fixture that keeps the solution's folder.
    _solution_fixture: SolutionFileFixture,
}

impl LongSolution {
    /// The number of files in the folder `docs`.
    const FILE_COUNT: usize = 1_250;

    /// Starts Rustide and opens a solution with the folder `docs`, which holds many files and is expanded, and the folder `tools` after it.
    ///
    /// # Errors
    ///
    /// Returns why Rustide could not be started.
    fn open() -> Result<Self, String> {
        let context = TestAppContext::single();
        let mut solution_fixture = SolutionFileFixture::default();
        let folders = vec![("docs".to_owned(), Self::files()), ("tools".to_owned(), vec!["notes.txt".to_owned()])];
        let overrides = SolutionFileOverrides { solution_folders: Override::Fixed(folders), ..SolutionFileOverrides::default() };
        let solution_file = solution_fixture.create_with(overrides);
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).map_err(|error| error.to_string())?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        let long_solution = Self { context, client, solution_file, _solution_fixture: solution_fixture };
        let opened = open_solution_as_a_person(&long_solution.context, &workbench, long_solution.solution_file.path());
        let docs = row_key(&long_solution.call("state_solution-explorer_tree", &json!({})).0, "docs").unwrap_or_default();
        let expanded = long_solution.call("command_solution-explorer_expand-node", &json!({ "node": docs }));
        if opened.is_err() || expanded.1 { Err(format!("open: {opened:?}, expand: {expanded:?}")) } else { Ok(long_solution) }
    }

    /// Returns the names of the files in `docs`, in the order the tree shows them.
    fn files() -> Vec<String> {
        (0..Self::FILE_COUNT).map(|index| format!("item{index:04}.md")).collect()
    }

    /// Sends `message` as an agent that connects for it, and returns the response.
    fn send(&self, message: Value) -> Option<Value> {
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
        let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        let allowed = vec![self.solution_file.folder().to_path_buf()];
        let responses = mcp_session(&self.context, &self.client, allowed, &[initialize, initialized, message]);
        self.context.run_until_parked();
        responses.into_iter().nth(1)
    }

    /// Calls the tool `name` with `arguments`, and returns the parsed text of its result and whether that is an error.
    fn call(&self, name: &str, arguments: &Value) -> (Value, bool) {
        tool_result(self.send(tool_call(2, name, arguments)).as_ref())
    }

    /// Reads the Solution Explorer part by part, with the arguments that `arguments` makes from the position of the next row, until it has as many rows as
    /// the answers say there are. Returns the texts of the rows and the number of rows of each part.
    fn read_tree(&self, arguments: impl Fn(usize) -> Value) -> (Vec<String>, Vec<usize>) {
        let mut texts: Vec<String> = Vec::new();
        let mut part_lengths = Vec::new();
        loop {
            let (part, is_error) = self.call("state_solution-explorer_tree", &arguments(texts.len()));
            assert!(!is_error, "from row {}: {part}", texts.len());
            assert_eq!(part.get("firstRow"), Some(&json!(texts.len())));
            let rows = searched_rows(&part);
            part_lengths.push(rows.len());
            texts.extend(rows.iter().map(|(text, _, _)| text.clone()));
            if rows.is_empty() || part.get("rowCount").and_then(Value::as_u64) <= u64::try_from(texts.len()).ok() {
                return (texts, part_lengths);
            }
        }
    }
}

/// Covers LONGSTATE-002, LONGSTATE-010 to LONGSTATE-012, LONGSTATE-020, LONGSTATE-023 and LONGSTATE-041 through MCP (AGENTS.md rules 61 and 62).
#[test]
fn serve_mcp_when_an_agent_reads_a_long_tree_in_parts_should_give_it_every_row_once_in_order() {
    // Arrange
    let long_solution = LongSolution::open().expect("the solution can be opened");

    // Act
    let full = long_solution.read_tree(|start| json!({ "start": start, "count": 5_000 }));
    let searching = long_solution.call("command_solution-explorer_search-for", &json!({ "text": "item" }));
    let results = long_solution.read_tree(|start| if start == 0 { json!({}) } else { json!({ "start": start.to_string() }) });

    // Assert
    let solution_row = full.0.first().cloned().unwrap_or_default();
    let matches = [vec![solution_row, "docs".to_owned()], LongSolution::files()].concat();
    assert!(!searching.1, "search: {searching:?}");
    assert!(full.0 == [matches.clone(), vec!["tools".to_owned()]].concat(), "the full tree: {:?}", full.0);
    assert_eq!(full.1, [1_000, 253]);
    assert!(results.0 == matches, "the results: {:?}", results.0);
    assert_eq!(results.1, [200, 200, 200, 200, 200, 200, 52]);
}

/// Covers LONGSTATE-022 through MCP: an agent goes from the selected row to the rows around it.
#[test]
fn serve_mcp_when_an_agent_selected_a_row_far_down_should_let_it_read_the_rows_around_it() {
    // Arrange
    let long_solution = LongSolution::open().expect("the solution can be opened");
    let (last_part, _) = long_solution.call("state_solution-explorer_tree", &json!({ "start": 1_000 }));
    let key = row_key(&last_part, "item1100.md").unwrap_or_default();
    let selecting = long_solution.call("command_solution-explorer_select-node", &json!({ "node": key }));

    // Act
    let (without_rows, _) = long_solution.call("state_solution-explorer_tree", &json!({ "count": 0 }));
    let selected_row = without_rows.get("selectedRow").and_then(Value::as_u64).unwrap_or_default();
    let (around, _) = long_solution.call("state_solution-explorer_tree", &json!({ "start": selected_row.saturating_sub(1), "count": 3 }));

    // Assert
    assert!(!selecting.1, "select: {selecting:?}");
    assert_eq!(without_rows.get("rows"), Some(&json!([])));
    let texts: Vec<String> = searched_rows(&around).into_iter().map(|(text, _, _)| text).collect();
    assert_eq!(texts, ["item1099.md", "item1100.md", "item1101.md"], "around row {selected_row}");
    assert_eq!(around.pointer("/rows/1/isSelected"), Some(&json!(true)), "around: {around}");
}

/// Covers LONGSTATE-003, LONGSTATE-014, LONGSTATE-040, QUESTION-060 and UNDOREDO-063 through MCP: only the tools of long states take a part.
#[test]
fn serve_mcp_when_an_agent_lists_the_state_tools_should_offer_a_part_only_where_it_can_ask_for_one() {
    // Arrange
    let long_solution = LongSolution::open().expect("the solution can be opened");

    // Act
    let listed = long_solution.send(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));

    // Assert
    let tools = listed.as_ref().and_then(|response| response.pointer("/result/tools")).and_then(Value::as_array).cloned().unwrap_or_default();
    let state_tools: Vec<(&str, usize)> = tools
        .iter()
        .filter_map(|tool| {
            let name = tool.get("name")?.as_str().filter(|name| name.starts_with("state_"))?;
            Some((name, tool.pointer("/inputSchema/properties")?.as_object()?.len()))
        })
        .collect();
    let offered = |name: &str| state_tools.iter().find(|(tool, _)| *tool == name).map(|(_, argument_count)| *argument_count);
    let long_states = [
        "state_build_projects",
        "state_error-list_entries",
        "state_find-in-files_results",
        "state_git_changed-files",
        "state_output_text",
        "state_solution-explorer_tree",
        "state_shell_question",
        "state_shell_undo-steps",
        "state_shell_redo-steps",
    ];
    for name in long_states {
        assert_eq!(offered(name), Some(2), "{name} is a long state: {state_tools:?}");
    }
    for name in [
        "state_error-list_window",
        "state_find-in-files_results-window",
        "state_find-in-files_search",
        "state_find-in-files_window",
        "state_quick-find_boxes",
        "state_shell_menus",
        "state_shell_status-bar",
        "state_shell_toolbar",
        "state_workspace_solution",
        "state_git_repository",
    ] {
        assert_eq!(offered(name), Some(0), "{name} is not a long state: {state_tools:?}");
    }
    for (name, argument_count) in state_tools {
        let takes_part = argument_count > 0;
        let answer = long_solution.send(tool_call(2, name, &json!({ "start": 0 }))).unwrap_or_default();
        assert!(argument_count == 0 || argument_count == 2, "{name} offers {argument_count} arguments");
        assert_eq!(tool_result(Some(&answer)).1, !takes_part, "{name}: {answer}");
        assert!(takes_part || answer.to_string().contains("start"), "the refusal names the argument: {name}: {answer}");
        assert!(!long_solution.call(name, &json!({})).1, "{name} is read without arguments");
    }
}

/// The command of the feature that [`register_greeting`] registers.
const GREET: &str = "greeting.greet";

/// Registers a feature with one command, a row for it in a menu that is only a title, a toolbar button and a status bar item.
fn register_greeting(app: &mut App) -> Result<(), RegistrationError> {
    let id = CommandId::new(GREET);
    let greet = Command::new(id, "Greet").with_shortcut("Ctrl+Alt+Shift+G");
    CommandDispatcher::register(
        app,
        greet,
        Some(Rc::new(|_, handler_app| {
            StatusMessage::set(handler_app, "Hello");
            Ok(())
        })),
    )?;
    let place = GroupPlace::new(5_000);
    register_menu_group(app, MenuGroup { id: "greeting.greet", menu: &["Analyze"], place, items: vec![MenuItem::Command(id)] })?;
    let button = move || ToolbarItem::Button(ToolbarButton::new(id, "collapse-all", "Greet").with_row_height());
    register_toolbar_group(app, ToolbarGroup { id: "greeting.greet", place, items: Rc::new(move |_| vec![button()]) })?;
    let items = Rc::new(move |_: &App| vec![StatusBarItem::new("greeter").with_command(id)]);
    register_status_bar_group(app, StatusBarGroup { id: "greeting.greet", side: StatusBarSide::Right, place, items })
}

/// Covers AGENTS.md rules 57, 61 and 62: what a feature contributes reaches an agent with no work of its own.
#[test]
fn serve_mcp_when_a_feature_contributes_to_the_shell_should_let_an_agent_read_and_run_its_contributions() {
    // Arrange
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let _workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    context.update(register_greeting).expect("the feature is new");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let messages = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        tool_call(3, "command_greeting_greet", &json!({})),
        tool_call(4, "state_shell_menus", &json!({})),
        tool_call(5, "state_shell_toolbar", &json!({})),
        tool_call(6, "state_shell_status-bar", &json!({})),
    ];

    // Act
    let responses = mcp_session(&context, &client, Vec::new(), &messages);

    // Assert
    let tools = responses.get(1).and_then(|response| response.pointer("/result/tools")).map_or_else(String::new, Value::to_string);
    assert!(tools.contains("\"command_greeting_greet\""), "the command is a tool: {tools}");
    assert!(!tool_result(responses.get(2)).1, "greet: {:?}", responses.get(2));
    let (menus, _) = tool_result(responses.get(3));
    let analyze = menus.as_array().and_then(|all| all.iter().find(|menu| menu.get("label") == Some(&json!("Analyze")))).cloned().unwrap_or_default();
    let row = json!({ "kind": "command", "command": GREET, "label": "Greet", "shortcut": "Ctrl+Alt+Shift+G", "isEnabled": true, "isImplemented": true });
    assert_eq!(analyze, json!({ "label": "Analyze", "title": "Analyze", "isImplemented": true, "rows": [row] }), "menus: {menus}");
    let (toolbar, _) = tool_result(responses.get(4));
    let button = json!({ "kind": "button", "command": GREET, "label": "Greet", "tooltip": "Greet", "isImplemented": true, "isEnabled": true });
    assert_eq!(entry_of(&toolbar, GREET), button, "toolbar: {toolbar}");
    let (status_bar, _) = tool_result(responses.get(5));
    let item = json!({ "side": "right", "text": "greeter", "command": GREET, "isImplemented": true, "isEnabled": true });
    assert_eq!(status_bar.get("text"), Some(&json!("Hello")), "status bar: {status_bar}");
    assert_eq!(entry_of(status_bar.get("items").unwrap_or(&Value::Null), GREET), item, "status bar: {status_bar}");
}

/// Covers BUILD-001, BUILD-032, BUILD-053, BUILD-073 and BUILDBASE-054 through MCP (AGENTS.md rules 61 to 63): an agent reads of a person's build what the
/// person sees, in the status bar and in the Build menu. It may not build itself, and trying to changes nothing. The host's program does not exist, so the
/// build fails.
#[test]
fn serve_mcp_when_a_person_has_built_should_let_an_agent_read_what_the_person_sees() {
    // Arrange
    let context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    open_solution_as_a_person(&context, &workbench, solution_file.path()).expect("the solution opens");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
    let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    let call = |name: &str| {
        let messages = [initialize.clone(), initialized.clone(), tool_call(2, name, &json!({}))];
        tool_result(mcp_session(&context, &client, Vec::new(), &messages).get(1))
    };
    let deadline = Instant::now() + Duration::from_secs(20);

    // Act
    let mut status_bar = Value::Null;
    while status_bar.get("command") != Some(&json!("view.error-list")) && Instant::now() < deadline {
        // The language host, which cannot start either, may say so in the place of the result. Then the person builds again; while a build runs this does
        // nothing.
        context.update(|app| CommandDispatcher::run(CommandId::new("build.build-solution"), &CommandArguments::default(), app));
        context.executor().advance_clock(Duration::from_millis(20));
        status_bar = call("state_shell_status-bar").0;
    }
    let (menus, _) = call("state_shell_menus");
    let (_, was_refused) = call("command_build_build-solution");
    let (status_bar_later, _) = call("state_shell_status-bar");

    // Assert
    assert_eq!(status_bar.get("text"), Some(&json!("Build failed, 1 error")), "status bar: {status_bar}");
    let build_menu = menus.as_array().and_then(|all| all.iter().find(|menu| menu.get("label") == Some(&json!("Build")))).cloned().unwrap_or_default();
    let rows = build_menu.get("rows").cloned().unwrap_or_default();
    let shown = ["build.build-solution", "build.rebuild-solution", "build.batch-build"]
        .map(|id| entry_of(&rows, id))
        .map(|row| row.get("isImplemented").and_then(Value::as_bool));
    assert_eq!(shown, [Some(true), Some(true), Some(false)], "the Build menu: {build_menu}");
    assert_eq!((was_refused, status_bar_later), (true, status_bar));
}

/// Covers OPTIONS-080 and OPTIONS-083 through MCP (AGENTS.md rules 61 to 63): an agent reads the options window and every setting, and can neither open the
/// window nor change anything in it.
#[test]
fn serve_mcp_when_a_person_uses_the_options_window_should_let_an_agent_read_it_only() {
    // Arrange
    let context = TestAppContext::single();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let _workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
    let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    let call = |name: &str| {
        let messages = [initialize.clone(), initialized.clone(), tool_call(2, name, &json!({}))];
        tool_result(mcp_session(&context, &client, Vec::new(), &messages).get(1))
    };

    // Act
    let (opening, was_opening_refused) = call("command_tools_options");
    let (while_closed, _) = call("state_options_window");
    let opened = context.update(|app| CommandDispatcher::run(CommandId::new("tools.options"), &CommandArguments::default(), app));
    let (while_open, _) = call("state_options_window");
    let (_, was_accepting_refused) = call("command_options_accept");
    let (later, _) = call("state_options_window");
    let (settings, _) = call("state_options_settings");

    // Assert
    assert_eq!((was_opening_refused, was_accepting_refused, opened), (true, true, CommandOutcome::Completed), "opening: {opening}");
    assert_eq!(while_closed, Value::Null);
    assert!(while_open.get("tree").is_some_and(Value::is_array), "the window: {while_open}");
    assert_eq!(later, while_open);
    let external_items =
        settings.as_array().and_then(|all| all.iter().find(|setting| setting.get("name") == Some(&json!("solution-explorer.search-within-external-items"))));
    assert_eq!(external_items.and_then(|setting| setting.get("value")), Some(&json!(false)), "settings: {settings}");
}

/// Covers DOCWELL-042, DOCWELL-044, DOCWELL-046, DOCWELL-047 and DOCWELL-048 through MCP (AGENTS.md rules 61 and 62): an agent opens a C# file, reads the
/// navigation bar's boxes and list, opens the member list and chooses a member.
#[test]
fn serve_mcp_when_an_agent_uses_the_navigation_bar_should_read_its_boxes_and_choose_a_member() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let file = folder.path().join("Cart.cs");
    let text = "namespace Shop;\nclass Cart\n{\n    private int _count;\n    public void Add(int amount) { }\n}\n";
    fs::write(&file, text).expect("the file can be written");
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let _workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let allowed = vec![folder.path().to_path_buf()];
    let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
    let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    let path = file.display().to_string();
    let caret_offset = text.find("_count").unwrap_or_default();
    let caret = caret_offset.to_string();

    // Act
    let opening = mcp_session(
        &context,
        &client,
        allowed.clone(),
        &[initialize.clone(), initialized.clone(), tool_call(2, "command_file_open-file", &json!({ "path": path }))],
    );
    context.run_until_parked();
    context.executor().advance_clock(Duration::from_millis(500));
    context.run_until_parked();
    let using = mcp_session(
        &context,
        &client,
        allowed,
        &[
            initialize,
            initialized,
            tool_call(3, "command_editor_set-selection", &json!({ "anchor": caret, "head": caret })),
            tool_call(4, "state_shell_documents", &json!({})),
            tool_call(5, "command_editor_navigation-bar_open", &json!({ "box": "member" })),
            tool_call(6, "state_shell_documents", &json!({})),
            tool_call(7, "command_editor_navigation-bar_choose", &json!({ "index": "0" })),
            tool_call(8, "state_shell_documents", &json!({})),
        ],
    );
    context.run_until_parked();

    // Assert
    assert!(!tool_result(opening.get(1)).1, "opening: {opening:?}");
    for response in opening.iter().skip(1).chain(using.iter().skip(1)) {
        assert!(!tool_result(Some(response)).1, "using: {response:?}");
    }
    let (boxes_documents, _) = tool_result(using.get(2));
    let boxes = document_state(&boxes_documents, &path).cloned().unwrap_or(Value::Null);
    assert_eq!(boxes.pointer("/navigationBar/isVisible"), Some(&json!(true)), "boxes: {boxes}");
    assert_eq!(boxes.pointer("/navigationBar/type/name"), Some(&json!("Shop.Cart")), "boxes: {boxes}");
    assert_eq!(boxes.pointer("/navigationBar/member/name"), Some(&json!("_count")), "boxes: {boxes}");
    assert_eq!(boxes.pointer("/navigationBar/member/accessibility"), Some(&json!("private")), "boxes: {boxes}");
    let (list_documents, _) = tool_result(using.get(4));
    let list = document_state(&list_documents, &path).and_then(|state| state.pointer("/navigationBar/list")).cloned().unwrap_or(Value::Null);
    assert_eq!(list.get("box"), Some(&json!("member")), "list: {list}");
    assert_eq!(list.pointer("/items/0/text"), Some(&json!("_count")), "list: {list}");
    assert_eq!(list.pointer("/items/1/text"), Some(&json!("Add(int amount)")), "list: {list}");
    let (chosen_documents, _) = tool_result(using.get(6));
    let chosen = document_state(&chosen_documents, &path).cloned().unwrap_or(Value::Null);
    assert_eq!(chosen.pointer("/navigationBar/list"), Some(&Value::Null), "choosing closes the list: {chosen}");
    assert_eq!(chosen.pointer("/selection/head"), Some(&json!(caret_offset)), "the caret moves to the member's name: {chosen}");
}
