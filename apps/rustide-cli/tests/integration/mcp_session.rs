//! Integration tests for starting MCP sessions: headless in this process, and attached to a running Rustide.

use std::{
    fs,
    io::{self, BufReader, Read as _, Write as _},
    path::{Path, PathBuf},
    process::Stdio,
    rc::Rc,
    sync::{
        Arc,
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::Duration,
};

use gpui::{App, TestAppContext};
use rustide::Workbench;
use rustide_automation::{listen_for_automation, start_automation};
use rustide_cli::{CliArguments, serve_attached_mcp, start_headless_mcp};
use rustide_commands::{CommandArguments, CommandId};
use rustide_git::{GitServiceOptions, RepositoryReading, fixtures::FakeRepositoryReader};
use rustide_platform::FolderWatch;
use rustide_testkit::{Override, link_folder};
use rustide_user_interface::{
    CommandDispatcher, ExitProgress, ExitWork, StateRegistry, StatusMessage, exit_progress, fixtures::with_mcp_on, register_exit_work,
};
use rustide_workspace::{
    HostLaunchOptions,
    fixtures::{SolutionFileFixture, SolutionFileOverrides},
};
use serde_json::{Value, json};

use crate::{
    mcp_switch::{context_with_mcp_on, write_settings},
    rustide_cli_program::rustide_cli,
    workbench_over_mcp::{git_that_reads_nothing, open_solution_as_a_person, row_key, tool_call, tool_result},
};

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
    let (context, _settings) = context_with_mcp_on().expect("the settings can be read");
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create();
    let arguments =
        CliArguments { solution: Some(solution_file.path().to_path_buf()), allowed_folders: Vec::new(), is_attaching: false, is_keeping_unsaved_work: false };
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
    let (context, _settings) = context_with_mcp_on().expect("the settings can be read");
    let mut solution_fixture = SolutionFileFixture::default();
    let solution_file = solution_fixture.create();
    let arguments =
        CliArguments { solution: Some(solution_file.path().to_path_buf()), allowed_folders: Vec::new(), is_attaching: false, is_keeping_unsaved_work: false };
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

/// Registers a feature in `context` that has ten seconds to finish. It tells when it is asked, with the state `git.repository` at that moment, and ends when
/// the returned sender is used or dropped.
fn finishing_feature(context: &TestAppContext) -> (async_channel::Receiver<Value>, async_channel::Sender<()>) {
    let (asked, was_asked) = async_channel::bounded(1);
    let (gate, opened) = async_channel::bounded::<()>(1);
    let finish = Rc::new(move |app: &mut App| {
        let _told = asked.try_send(StateRegistry::read(app, "git.repository").unwrap_or_default());
        let gate_opened = opened.clone();
        app.spawn(async move |_| {
            let _opened = gate_opened.recv().await;
            Ok(())
        })
    });
    let work = ExitWork { name: "Test", limit: Duration::from_secs(10), finish };
    let registered = context.update(|app| register_exit_work(app, work));
    assert_eq!(registered, Ok(()));
    (was_asked, gate)
}

/// Lets `context` run until the feature behind `was_asked` is asked to finish, and returns what it was sent then. The end of the input arrives from another
/// thread, so this waits for real. When Rustide asks no feature at all, the test goes on after a while instead of hanging.
fn wait_until_asked(context: &TestAppContext, was_asked: &async_channel::Receiver<Value>) -> Option<Value> {
    let given_up = was_asked.clone();
    let (waiting, has_ended) = mpsc::channel::<()>();
    let watcher = thread::spawn(move || {
        if has_ended.recv_timeout(Duration::from_secs(10)) == Err(RecvTimeoutError::Timeout) {
            given_up.close();
        }
    });
    let sent = context.foreground_executor().block_test(was_asked.recv()).ok();
    drop(waiting);
    let _joined = watcher.join();
    sent
}

/// Covers EXITING-001 and EXITING-021: without a window Rustide waits as well, and the services that features need to finish are there until the end.
#[test]
fn start_headless_mcp_when_input_ends_should_keep_the_services_until_every_feature_has_finished() {
    // Arrange
    let (context, _settings) = context_with_mcp_on().expect("the settings can be read");
    let (input_reader, input_writer) = io::pipe().expect("a pipe can be created");
    let arguments = CliArguments { solution: None, allowed_folders: Vec::new(), is_attaching: false, is_keeping_unsaved_work: false };
    let started = context.update(|app| start_headless_mcp(app, arguments, git_that_reads_nothing(), BufReader::new(input_reader), io::sink()));
    let (was_asked, gate) = finishing_feature(&context);
    let at_first = context.read(|app| StateRegistry::read(app, "git.repository")).unwrap_or_default();
    context.executor().allow_parking();

    // Act
    drop(input_writer);
    let when_asked = wait_until_asked(&context, &was_asked);
    context.run_until_parked();

    // Assert
    assert_eq!(started, Ok(()));
    assert!(at_first.get("status").is_some_and(|status| !status.is_null()), "{at_first}");
    assert_eq!(when_asked.as_ref(), Some(&at_first), "the service for Git is there when features begin to finish");
    assert_eq!(context.read(exit_progress), ExitProgress::Finishing);
    assert_eq!(context.read(|app| StateRegistry::read(app, "git.repository")), Some(at_first), "and as long as one of them goes on");
    drop(gate);
    context.run_until_parked();
    assert_eq!(context.read(exit_progress), ExitProgress::Ended);
}

/// Covers EXITING-011 and EXITING-021 with QUESTION-065: nobody is left who could answer a question, so Rustide ends even with unsaved changes.
#[test]
fn start_headless_mcp_when_input_ends_with_unsaved_changes_should_not_wait_for_an_answer() {
    // Arrange
    let (context, _settings) = context_with_mcp_on().expect("the settings can be read");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = folder.path().join("notes.txt");
    fs::write(&file, "one\n").expect("the file can be written");
    let (input_reader, input_writer) = io::pipe().expect("a pipe can be created");
    let arguments = CliArguments { solution: None, allowed_folders: Vec::new(), is_attaching: false, is_keeping_unsaved_work: false };
    let started = context.update(|app| start_headless_mcp(app, arguments, git_that_reads_nothing(), BufReader::new(input_reader), io::sink()));
    let (was_asked, gate) = finishing_feature(&context);
    drop(gate);
    let commands = [
        ("file.open-file", CommandArguments::default().with("path", file.to_string_lossy())),
        ("editor.set-selection", CommandArguments::default().with("anchor", "0")),
        ("editor.insert-text", CommandArguments::default().with("text", "changed ")),
    ];
    let outcomes = commands.map(|(id, command_arguments)| {
        let outcome = context.update(|app| CommandDispatcher::run(CommandId::new(id), &command_arguments, app));
        context.run_until_parked();
        outcome
    });
    let documents = context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
    context.executor().allow_parking();

    // Act
    drop(input_writer);
    let asked = wait_until_asked(&context, &was_asked);
    context.run_until_parked();

    // Assert
    assert_eq!(started, Ok(()));
    assert_eq!(documents.pointer("/documents/0/isDirty"), Some(&json!(true)), "{outcomes:?}, {documents}");
    assert!(asked.is_some(), "the features were not asked to finish");
    assert_eq!(context.read(exit_progress), ExitProgress::Ended);
}

/// Covers EXITING-013 and EXITING-021 in a process of its own, which is the only way to see that Rustide really ends: every request is answered, and the choice
/// that the last one made is on the disk.
#[test]
fn rustide_cli_when_its_input_ends_should_have_answered_and_written_the_settings_before_the_process_ends() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    write_settings(folder.path(), &json!({ "mcp.enabled": true })).expect("the settings can be written");
    let mut process = rustide_cli()
        .arg("mcp")
        .env("XDG_CONFIG_HOME", folder.path())
        .env("XDG_STATE_HOME", folder.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the program can be started");
    let choice = tool_call(3, "command_solution-explorer_search-within-external-items", &json!({}));
    let mut input = process.stdin.take().expect("the input is a pipe");
    input.write_all(format!("{SESSION}{choice}\n").as_bytes()).expect("the program reads");

    // Act
    drop(input);
    let output = process.wait_with_output().expect("the program ends");

    // Assert
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{:?}", output.status);
    assert_eq!(response_ids(&text), [1, 2, 3], "output: {text}");
    let settings = files_below(folder.path()).iter().find_map(|path| fs::read_to_string(path).ok().filter(|_| path.ends_with("settings.json")));
    assert!(settings.as_ref().is_some_and(|settings| settings.contains("search-within-external-items")), "settings: {settings:?}");
}

/// Returns the files in the folders of `folder`.
fn files_below(folder: &Path) -> Vec<PathBuf> {
    let entries =
        |parent: &Path| fs::read_dir(parent).map_or_else(|_| Vec::new(), |found| found.filter_map(|entry| Some(entry.ok()?.path())).collect::<Vec<_>>());
    entries(folder).iter().flat_map(|inner| entries(inner)).collect()
}

#[test]
fn serve_attached_mcp_when_a_rustide_listens_should_serve_it_and_otherwise_fail() {
    // Arrange
    let context = TestAppContext::single();
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let endpoint = listen_for_automation(client).expect("a loopback port can be opened");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let endpoint_file = folder.path().join("endpoint.json");
    endpoint.write(&endpoint_file).expect("the endpoint file can be written");
    let missing_file = folder.path().join("missing.json");
    let (sender, receiver) = async_channel::bounded(1);

    // Act
    context.executor().allow_parking();
    let worker = thread::spawn(move || {
        let mut output = Vec::new();
        let attached = serve_attached_mcp(&CliArguments::default(), &endpoint_file, SESSION.as_bytes(), &mut output);
        let missing = serve_attached_mcp(&CliArguments::default(), Path::new(&missing_file), SESSION.as_bytes(), &mut Vec::new());
        let _sent = sender.send_blocking((attached, missing, String::from_utf8_lossy(&output).into_owned()));
    });
    let (attached, missing, output) = context.foreground_executor().block_test(receiver.recv()).expect("the worker answers");
    let _joined = worker.join();

    // Assert
    assert_eq!(attached, Ok(()));
    assert_eq!(response_ids(&output), [1, 2], "output: {output}");
    assert!(missing.is_err());
}

/// Returns the arguments that allow the folder `usable` and then `refused`.
fn allowing(usable: &Path, refused: &Path) -> CliArguments {
    CliArguments { solution: None, allowed_folders: vec![usable.to_path_buf(), refused.to_path_buf()], is_attaching: false, is_keeping_unsaved_work: false }
}

/// Creates the folder `usable` and the link `broken` to a folder that does not exist in `root`. Returns the usable folder, and the ones that keep a session
/// from starting: one that is missing, and the link.
///
/// # Errors
///
/// Returns why something could not be made.
fn usable_and_refused_folders(root: &Path) -> io::Result<(PathBuf, [PathBuf; 2])> {
    let [usable, broken] = ["usable", "broken"].map(|name| root.join(name));
    fs::create_dir_all(&usable)?;
    link_folder(&root.join("gone"), &broken)?;
    Ok((usable, [root.join("missing"), broken]))
}

/// Covers MCPOPTIONS-059, its sentence about a folder of the command line that does not exist or cannot be followed to its end, for a headless Rustide.
#[test]
fn start_headless_mcp_when_an_allowed_folder_leads_nowhere_should_not_start_and_name_it() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let (usable, refused_folders) = usable_and_refused_folders(root.path()).expect("the folders can be made");
    for refused in refused_folders {
        let context = TestAppContext::single();

        // Act
        let started = context
            .update(|app| start_headless_mcp(app, allowing(&usable, &refused), git_that_reads_nothing(), BufReader::new(SESSION.as_bytes()), io::sink()));

        // Assert
        let message = started.expect_err("the session does not start");
        assert!(message.contains(&refused.display().to_string()), "{message}");
        assert!(!message.contains(&usable.display().to_string()), "only the one that leads nowhere is named: {message}");
    }
}

/// Covers MCPOPTIONS-059, its sentence about a folder of the command line that does not exist or cannot be followed to its end, for the desktop Rustide.
#[test]
fn serve_attached_mcp_when_an_allowed_folder_leads_nowhere_should_not_start_and_name_it() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let (usable, refused_folders) = usable_and_refused_folders(root.path()).expect("the folders can be made");
    let context = TestAppContext::single();
    let (client, answering) = context.update(with_mcp_on(start_automation));
    answering.detach();
    let endpoint = listen_for_automation(client).expect("a loopback port can be opened");
    let endpoint_file = root.path().join("endpoint.json");
    endpoint.write(&endpoint_file).expect("the endpoint file can be written");
    for refused in refused_folders {
        let (arguments, session_endpoint_file) = (allowing(&usable, &refused), endpoint_file.clone());
        let (sender, receiver) = async_channel::bounded(1);

        // Act
        context.executor().allow_parking();
        let worker = thread::spawn(move || {
            let mut output = Vec::new();
            let served = serve_attached_mcp(&arguments, &session_endpoint_file, SESSION.as_bytes(), &mut output);
            let _sent = sender.send_blocking((served, String::from_utf8_lossy(&output).into_owned()));
        });
        let (served, output) = context.foreground_executor().block_test(receiver.recv()).expect("the worker answers");
        let _joined = worker.join();

        // Assert
        let message = served.expect_err("the session does not start");
        assert!(message.contains(&refused.display().to_string()), "{message}");
        assert!(!message.contains(&usable.display().to_string()), "only the one that leads nowhere is named: {message}");
        assert_eq!(output, "", "the agent is answered nothing");
    }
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
    let (context, _settings) = context_with_mcp_on().expect("the settings can be read");
    let mut solution_fixture = SolutionFileFixture::default();
    let (solution_file, other_solution) = (solution_fixture.create(), solution_fixture.create());
    let path = solution_file.path().display().to_string();
    let allowed_folders = vec![other_solution.folder().to_path_buf()];
    let arguments = CliArguments { solution: Some(solution_file.path().to_path_buf()), allowed_folders, is_attaching: false, is_keeping_unsaved_work: false };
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
    context.executor().allow_parking();
    let worker = thread::spawn(move || {
        let mut output = Vec::new();
        let served = serve_attached_mcp(&CliArguments::default(), &endpoint_file, input.as_bytes(), &mut output);
        let _sent = sender.send_blocking(served.map(|()| String::from_utf8_lossy(&output).into_owned()));
    });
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
    let (client, answering) = context.update(with_mcp_on(start_automation));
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
