//! Integration tests for starting MCP sessions: headless in this process, and attached to a running Rustide.

use std::{
    fs,
    io::{self, BufReader, Read as _, Write as _},
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{listen_for_automation, start_automation};
use rustide_cli::{CliArguments, serve_attached_mcp, start_headless_mcp};
use rustide_git::{GitServiceOptions, RepositoryReading, fixtures::FakeRepositoryReader};
use rustide_platform::FolderWatch;
use rustide_testkit::Override;
use rustide_user_interface::{StateRegistry, StatusMessage};
use rustide_workspace::{
    HostLaunchOptions,
    fixtures::{SolutionFileFixture, SolutionFileOverrides},
};
use serde_json::{Value, json};

use crate::workbench_over_mcp::{git_that_reads_nothing, open_solution_as_a_person, row_key, tool_call, tool_result};

/// The messages of a short session: initialize, then list the tools.
const SESSION: &str = concat!(
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#,
    "\n",
    r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
    "\n",
);

/// Returns the ids of the responses in `output`, in order.
fn response_ids(output: &str) -> Vec<u64> {
    output.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()?.get("id")?.as_u64()).collect()
}

#[test]
fn start_headless_mcp_when_input_ends_should_have_answered_and_quit() {
    // Arrange
    let context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create();
    let arguments = CliArguments { solution: Some(solution_file.path().to_path_buf()), allowed_folders: Vec::new(), is_attaching: false };
    let (output_reader, output_writer) = io::pipe().expect("a pipe can be created");
    let (sender, receiver) = async_channel::bounded(1);
    let reader = thread::spawn(move || {
        let mut output = String::new();
        let read = BufReader::new(output_reader).read_to_string(&mut output);
        let _sent = sender.send_blocking(read.map_or_else(|_| String::new(), |_| output));
    });

    // Act
    let started = context.update(|app| start_headless_mcp(app, arguments, git_that_reads_nothing(), BufReader::new(SESSION.as_bytes()), output_writer));
    context.executor().allow_parking();
    let output = context.foreground_executor().block_test(receiver.recv()).unwrap_or_default();
    let _joined = reader.join();

    // Assert
    assert_eq!(started, Ok(()));
    assert_eq!(response_ids(&output), [1, 2], "output: {output}");
    assert!(output.contains("state_solution-explorer_tree"), "output: {output}");
}

/// Covers GITBASE-080 for the whole session: nothing but the session keeps the workbench, and with it the Git service, whose state an agent reads.
#[test]
fn start_headless_mcp_when_the_session_goes_on_should_still_show_the_repository() {
    // Arrange
    let context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create();
    let arguments = CliArguments { solution: Some(solution_file.path().to_path_buf()), allowed_folders: Vec::new(), is_attaching: false };
    let reader = FakeRepositoryReader::default();
    let (watch, events, _) = FolderWatch::with_reporter();
    let git_options = GitServiceOptions::new(Arc::new(reader.clone())).with_folder_watch(watch, events);
    let (input_reader, input_writer) = io::pipe().expect("a pipe can be created");
    let (opened_sender, opened) = async_channel::bounded::<()>(1);
    let _subscription = context.update(|app| {
        app.observe_global::<StatusMessage>(move |observer_app| {
            if StateRegistry::read(observer_app, "workspace.solution").is_some_and(|solution| !solution.is_null()) {
                opened_sender.close();
            }
        })
    });

    // Act
    let started = context.update(|app| start_headless_mcp(app, arguments, git_options, BufReader::new(input_reader), io::sink()));

    // Assert
    context.executor().allow_parking();
    let _closed = context.foreground_executor().block_test(opened.recv());
    context.run_until_parked();
    let was_read = reader.next_read().is_some_and(|read| read.answer(RepositoryReading::NoRepository));
    context.run_until_parked();
    let repository = context.read(|app| StateRegistry::read(app, "git.repository")).unwrap_or_default();
    drop(input_writer);
    assert_eq!(started, Ok(()));
    assert!(was_read, "the repository of the solution is read");
    assert_eq!(repository.get("status"), Some(&json!("no-repository")), "state: {repository}");
}

#[test]
fn serve_attached_mcp_when_a_rustide_listens_should_serve_it_and_otherwise_fail() {
    // Arrange
    let context = TestAppContext::single();
    let (client, answering) = context.update(start_automation);
    answering.detach();
    let endpoint = listen_for_automation(client).expect("a loopback port can be opened");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let endpoint_file = folder.path().join("endpoint.json");
    endpoint.write(&endpoint_file).expect("the endpoint file can be written");
    let missing_file = folder.path().join("missing.json");
    let (sender, receiver) = async_channel::bounded(1);

    // Act
    let worker = thread::spawn(move || {
        let mut output = Vec::new();
        let attached = serve_attached_mcp(&CliArguments::default(), &endpoint_file, SESSION.as_bytes(), &mut output);
        let missing = serve_attached_mcp(&CliArguments::default(), Path::new(&missing_file), SESSION.as_bytes(), &mut Vec::new());
        let _sent = sender.send_blocking((attached, missing, String::from_utf8_lossy(&output).into_owned()));
    });
    context.executor().allow_parking();
    let (attached, missing, output) = context.foreground_executor().block_test(receiver.recv()).expect("the worker answers");
    let _joined = worker.join();

    // Assert
    assert_eq!(attached, Ok(()));
    assert_eq!(response_ids(&output), [1, 2], "output: {output}");
    assert!(missing.is_err());
}

/// Returns the lines of a session that initializes and then sends `messages`.
fn session_lines(messages: &[Value]) -> String {
    let lines = messages.iter().map(|message| format!("{message}\n")).collect::<Vec<_>>().concat();
    format!("{SESSION}{lines}")
}

/// Returns the response with the id `id` in `output`.
fn response_of(output: &str, id: u64) -> Option<Value> {
    output.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()).find(|response| response.get("id") == Some(&json!(id)))
}

/// Covers ADR 0006, the paragraph on the command line: the user chose the solution that `--solution` names, so it opens without the permission to open
/// solutions, while the agent of the same session still cannot open another one.
#[test]
fn start_headless_mcp_when_a_solution_is_named_should_have_it_open_without_a_permission() {
    // Arrange
    let context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let (solution_file, other_solution) = (solution_fixture.create(), solution_fixture.create());
    let path = solution_file.path().display().to_string();
    let allowed_folders = vec![other_solution.folder().to_path_buf()];
    let arguments = CliArguments { solution: Some(solution_file.path().to_path_buf()), allowed_folders, is_attaching: false };
    let (input_reader, mut input_writer) = io::pipe().expect("a pipe can be created");
    let (output_reader, output_writer) = io::pipe().expect("a pipe can be created");
    let (opened_sender, opened) = async_channel::bounded::<()>(1);
    let _subscription = context.update(|app| {
        app.observe_global::<StatusMessage>(move |observer_app| {
            if StateRegistry::read(observer_app, "workspace.solution").is_some_and(|solution| !solution.is_null()) {
                opened_sender.close();
            }
        })
    });
    let (sender, receiver) = async_channel::bounded(1);
    let reader = thread::spawn(move || {
        let mut output = String::new();
        let read = BufReader::new(output_reader).read_to_string(&mut output);
        let _sent = sender.send_blocking(read.map_or_else(|_| String::new(), |_| output));
    });

    // Act
    let started = context.update(|app| start_headless_mcp(app, arguments, git_that_reads_nothing(), BufReader::new(input_reader), output_writer));
    let status = context.read(StatusMessage::text);
    assert!(status.contains(&path), "the solution is being opened: {status}");
    context.executor().allow_parking();
    let _closed = context.foreground_executor().block_test(opened.recv());
    let other_path = json!({ "path": other_solution.path().display().to_string() });
    let messages = [tool_call(3, "command_file_open-project-solution", &other_path), tool_call(4, "state_workspace_solution", &json!({}))];
    let written = input_writer.write_all(session_lines(&messages).as_bytes());
    drop(input_writer);
    let output = context.foreground_executor().block_test(receiver.recv()).unwrap_or_default();
    let _joined = reader.join();

    // Assert
    assert_eq!(started, Ok(()));
    assert!(written.is_ok(), "{written:?}");
    let (refused, is_error) = tool_result(response_of(&output, 3).as_ref());
    assert!(is_error && refused.to_string().contains("Open Solutions"), "the agent opens another solution: {refused}");
    let (solution, _) = tool_result(response_of(&output, 4).as_ref());
    assert_eq!(solution.get("path"), Some(&json!(path)), "output: {output}");
}

/// Attaches to the Rustide that published `endpoint_file`, with no folder allowed, sends `messages`, and returns what the session wrote, or why it failed.
fn attached_session(context: &TestAppContext, endpoint_file: PathBuf, messages: &[Value]) -> Result<String, String> {
    let input = session_lines(messages);
    let (sender, receiver) = async_channel::bounded(1);
    let worker = thread::spawn(move || {
        let mut output = Vec::new();
        let served = serve_attached_mcp(&CliArguments::default(), &endpoint_file, input.as_bytes(), &mut output);
        let _sent = sender.send_blocking(served.map(|()| String::from_utf8_lossy(&output).into_owned()));
    });
    context.executor().allow_parking();
    let output = context.foreground_executor().block_test(receiver.recv()).map_err(|error| error.to_string())?;
    let _joined = worker.join();
    context.run_until_parked();
    output
}

/// Covers ADR 0006, its last paragraph of the decision: the permission to open solutions says nothing about the solution a person has opened. An attached agent
/// reads it, works in it and opens files of its folder.
#[test]
fn serve_attached_mcp_when_a_person_opened_a_solution_should_let_the_agent_work_in_it() {
    // Arrange
    let context = TestAppContext::single();
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create_with(SolutionFileOverrides {
        solution_folders: Override::Fixed(vec![("docs".to_owned(), vec!["readme.md".to_owned()])]),
        ..SolutionFileOverrides::default()
    });
    let readme = solution_file.folder().join("readme.md").display().to_string();
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).expect("the workbench is created once");
    let (client, answering) = context.update(start_automation);
    answering.detach();
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let endpoint_file = folder.path().join("endpoint.json");
    let endpoint = listen_for_automation(client).expect("a loopback port can be opened");
    endpoint.write(&endpoint_file).expect("the endpoint file can be written");
    open_solution_as_a_person(&context, &workbench, solution_file.path()).expect("the solution opens");

    // Act
    let reading = [tool_call(3, "state_workspace_solution", &json!({})), tool_call(4, "state_solution-explorer_tree", &json!({}))];
    let read = attached_session(&context, endpoint_file.clone(), &reading).expect("the agent can attach");
    let docs = row_key(&tool_result(response_of(&read, 4).as_ref()).0, "docs").unwrap_or_default();
    let working = [
        tool_call(5, "command_solution-explorer_expand-node", &json!({ "node": docs })),
        tool_call(6, "state_solution-explorer_tree", &json!({})),
        tool_call(7, "command_file_open-file", &json!({ "path": readme })),
        tool_call(8, "command_editor_insert-text", &json!({ "text": "changed" })),
        tool_call(9, "command_file_save", &json!({})),
    ];
    let worked = attached_session(&context, endpoint_file, &working).expect("the agent can attach again");

    // Assert
    let (solution, _) = tool_result(response_of(&read, 3).as_ref());
    assert_eq!(solution.get("path"), Some(&json!(solution_file.path().display().to_string())), "{read}");
    for id in 5..=9 {
        assert!(!tool_result(response_of(&worked, id).as_ref()).1, "request {id}: {worked}");
    }
    assert!(row_key(&tool_result(response_of(&worked, 6).as_ref()).0, "readme.md").is_some(), "{worked}");
    assert_eq!(fs::read_to_string(&readme).ok().as_deref(), Some("changed"));
}
