//! Behavior tests for the folders that an AI agent may use (MCPOPTIONS-059, AGENTS.md rule 63): they belong to its connection, are said once when it connects,
//! and count however a file is named. The agents here use MCP, or the connection of the desktop Rustide, whose lines are written out.

use std::{
    cell::RefCell,
    error::Error,
    fs,
    io::{self, BufRead as _, BufReader, Write as _},
    net::{Ipv4Addr, TcpStream},
    path::{Path, PathBuf},
    rc::Rc,
    thread,
    time::Duration,
};

use gpui::{TestAppContext, VisualTestContext};
use rustide::{Workbench, main_window_bounds, open_main_window};
use rustide_automation::{
    AutomationClient as _, AutomationEndpoint, AutomationRequest, AutomationResponse, ChannelAutomationClient, RunOutcome, answer_request,
    listen_for_automation, start_automation,
};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOutcome, ParameterKind};
use rustide_testkit::link_folder;
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, ErrorListService, FileAccess, OutputService, SolutionService, StateRegistry, fixtures::with_mcp_on, follow_changed_files,
};
use rustide_workspace::{EntryPlace, ErrorListEntry, FilePlace, HostLaunchOptions, OutputEntry, OutputMessage, Severity, SourcePosition};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, row_key, start_with_solution, tool_call, tool_result};

/// What an agent is told about a file outside its folders.
const REFUSAL: &str = "This did not run. The file is outside the folders AI agents may use.";

/// The text that every file has at first.
const TEXT: &str = "alpha beta\ngamma\n";

/// The text that another program writes to a file while its document is open.
const WRITTEN_BY_ANOTHER_PROGRAM: &str = "alpha beta\ndelta\n";

/// The options pages of MCP with the setting that the user ticks on each, so that agents may discard unsaved work: the main switch and the permission.
const DISCARD_SWITCHES: [(&str, &str); 2] = [("mcp.general", "mcp.enabled"), ("mcp.dangerous-actions", "mcp.allow-discard-unsaved-work")];

/// A file in the solution's folder.
const INSIDE: &str = "solution/inside.txt";

/// A file in the folder that most agents here were given.
const GIVEN: &str = "given/given.txt";

/// A file in a folder that no agent was given, unless a test says so.
const OUTSIDE: &str = "outside/outside.txt";

/// The way to the file `outside/behind.txt` through the link `given/link`.
const LINKED: &str = "given/link/behind.txt";

/// A file in the folder of the other solution.
const OTHER: &str = "other/other.txt";

/// A workbench with the solution `solution/Shop.slnx`, which names files in its own folder and in others.
struct FolderShell {
    /// The application.
    context: TestAppContext,
    /// The workbench.
    workbench: Workbench,
    /// A client from which each agent gets a connection of its own.
    client: ChannelAutomationClient,
    /// The folder with all the files.
    root: TempDir,
}

/// An agent with a connection of its own, which ends when this is dropped.
struct Agent {
    /// The connection.
    client: ChannelAutomationClient,
    /// The folders given on the command line of the program that speaks for the agent.
    folders: Vec<PathBuf>,
}

/// What is in a document and in its file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Content {
    /// The version of the text, which every edit changes, also one that is undone.
    version: Option<u64>,
    /// The text.
    text: Option<String>,
    /// Whether it has unsaved changes.
    is_dirty: Option<bool>,
    /// The text of the file.
    on_disk: Option<String>,
}

impl FolderShell {
    /// Creates the files and the workbench, and opens the solution as a person.
    ///
    /// # Errors
    ///
    /// Returns why something could not be set up.
    fn new() -> Result<Self, Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        for name in [INSIDE, GIVEN, OUTSIDE, "outside/behind.txt", OTHER] {
            let path = root.path().join(name);
            fs::create_dir_all(path.parent().unwrap_or(&path))?;
            fs::write(path, TEXT)?;
        }
        link_folder(&root.path().join("outside"), &root.path().join("given").join("link"))?;
        let files = ["inside.txt", "../given/given.txt", "../outside/outside.txt", "../given/link/behind.txt"].map(|path| format!("<File Path=\"{path}\" />"));
        fs::write(root.path().join("solution/Shop.slnx"), format!("<Solution><Folder Name=\"/Docs/\">{}</Folder></Solution>", files.concat()))?;
        fs::write(root.path().join("other/Other.slnx"), "<Solution />")?;
        let context = TestAppContext::single();
        let host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let workbench = context.update(|app| Workbench::create_with_git(app, host, git_that_reads_nothing()))?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        let shell = Self { context, workbench, client, root };
        shell.open_solution("solution/Shop.slnx")?;
        let docs = row_key(&shell.state("solution-explorer.tree"), "Docs").ok_or("the solution has no folder")?;
        shell.run("solution-explorer.expand-node", &[("node", &docs)]);
        Ok(shell)
    }

    /// Returns the path of `name`.
    fn path(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.root.path().to_path_buf(), |path, part| path.join(part))
    }

    /// Returns the path of `name` as the argument of a command.
    fn argument(&self, name: &str) -> String {
        self.path(name).to_string_lossy().into_owned()
    }

    /// Opens the solution `name` as a person.
    ///
    /// # Errors
    ///
    /// Returns the outcome of the command when it did not open it.
    fn open_solution(&self, name: &str) -> Result<(), String> {
        open_solution_as_a_person(&self.context, &self.workbench, &self.path(name)).map_err(|outcome| format!("{outcome:?}"))
    }

    /// Lets everything that was started end.
    fn settle(&self) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(Duration::from_secs(1));
        self.context.run_until_parked();
    }

    /// Runs the command `id` with the arguments `pairs` as a person.
    fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.settle();
        outcome
    }

    /// Opens the document `name` and types `typed` at its start, as a person.
    fn open_and_change(&self, name: &str, typed: &str) {
        self.run("file.open-file", &[("path", &self.argument(name))]);
        self.run("editor.insert-text", &[("text", typed)]);
    }

    /// Switches MCP and Discard Unsaved Work on as the user does: in the options window, on the page of each, and with OK.
    ///
    /// # Errors
    ///
    /// Returns the step that did not work, with its outcome.
    fn let_agents_discard_unsaved_work(&self) -> Result<(), String> {
        for (page, setting) in DISCARD_SWITCHES {
            let steps =
                [("tools.options", vec![("page", page)]), ("options.set-value", vec![("setting", setting), ("value", "true")]), ("options.accept", vec![])];
            for (id, pairs) in steps {
                let outcome = self.run(id, &pairs);
                if outcome != CommandOutcome::Completed {
                    return Err(format!("the user cannot switch {setting} on with {id}: {outcome:?}"));
                }
            }
        }
        Ok(())
    }

    /// Opens the main window and makes it the active one, in which nobody presses anything for a long time, so that Rustide may ask by itself. Returns the
    /// window, or `None` when it did not open.
    fn open_quiet_window(&self) -> Option<VisualTestContext> {
        self.context.update(|app| {
            let bounds = main_window_bounds(app, false);
            open_main_window(app, &self.workbench, bounds);
        });
        self.context.run_until_parked();
        let mut window = VisualTestContext::from_window(self.context.windows().into_iter().next()?, &self.context);
        window.update(|main, _| main.activate_window());
        window.run_until_parked();
        self.context.executor().advance_clock(Duration::from_secs(60));
        self.context.run_until_parked();
        Some(window)
    }

    /// Lets the open documents follow the files `names`, which another program has changed, and then lets a moment pass in which nobody presses anything, so
    /// that Rustide asks about those with unsaved changes.
    fn follow_changes(&self, names: &[&str]) {
        let paths: Vec<PathBuf> = names.iter().map(|name| self.path(name)).collect();
        self.context.update(|app| follow_changed_files(&self.workbench.documents, &paths, app));
        for _ in 0..3 {
            self.settle();
        }
    }

    /// Returns the value of the state `name`.
    fn state(&self, name: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, name)).unwrap_or_default()
    }

    /// Returns the open document of the file `name`, or `None`. A document that was opened from the Solution Explorer can have another spelling of the path.
    fn document(&self, name: &str) -> Option<Value> {
        let file = fs::canonicalize(self.path(name)).ok()?;
        let is_of_file =
            |document: &&Value| document.get("path").and_then(Value::as_str).is_some_and(|path| fs::canonicalize(path).is_ok_and(|found| found == file));
        self.state("shell.documents").get("documents")?.as_array()?.iter().find(is_of_file).cloned()
    }

    /// Returns what is in the document `name` and in its file.
    fn content(&self, name: &str) -> Content {
        let document = self.document(name).unwrap_or_default();
        Content {
            version: document.pointer("/state/version").and_then(Value::as_u64),
            text: document.pointer("/state/text").and_then(Value::as_str).map(str::to_owned),
            is_dirty: document.get("isDirty").and_then(Value::as_bool),
            on_disk: fs::read_to_string(self.path(name)).ok(),
        }
    }

    /// Returns the key of the Solution Explorer's row for the file `name`.
    fn node(&self, name: &str) -> String {
        row_key(&self.state("solution-explorer.tree"), file_name(name)).unwrap_or_default()
    }

    /// Returns a new agent for which the folders `names` were given on the command line.
    fn agent(&self, names: &[&str]) -> Agent {
        Agent { client: self.client.new_connection(), folders: names.iter().map(|name| self.path(name)).collect() }
    }

    /// Calls the tools `calls` as `agent`, and returns the parsed text of each result and whether it is an error.
    fn call(&self, agent: &Agent, calls: &[(&str, Value)]) -> Vec<(Value, bool)> {
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
        let mut messages = vec![initialize, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })];
        messages.extend((2..).zip(calls).map(|(id, (name, arguments))| tool_call(id, name, arguments)));
        let responses = mcp_session(&self.context, &agent.client, agent.folders.clone(), &messages);
        self.settle();
        responses.iter().skip(1).map(|response| tool_result(Some(response))).collect()
    }

    /// Calls the tool `name` with `arguments` as `agent`.
    fn call_one(&self, agent: &Agent, name: &str, arguments: Value) -> (Value, bool) {
        self.call(agent, &[(name, arguments)]).into_iter().next().unwrap_or((Value::Null, true))
    }

    /// Sends `lines` over one new connection to the Rustide that listens at `endpoint`, each after the answer to the one before, and returns the answers.
    ///
    /// # Errors
    ///
    /// Returns why the connection failed.
    fn send_lines(&self, endpoint: &AutomationEndpoint, lines: &[Value]) -> io::Result<Vec<Value>> {
        let (port, token) = (endpoint.port, endpoint.token.clone());
        let lines: Vec<String> = lines.iter().map(Value::to_string).collect();
        let (sender, receiver) = async_channel::bounded(1);
        let worker = thread::spawn(move || {
            let exchange = || {
                let mut writer = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
                let mut reader = BufReader::new(writer.try_clone()?);
                writeln!(writer, "{token}")?;
                lines
                    .iter()
                    .map(|line| {
                        writeln!(writer, "{line}")?;
                        let mut answer = String::new();
                        reader.read_line(&mut answer)?;
                        serde_json::from_str(&answer).map_err(io::Error::from)
                    })
                    .collect::<io::Result<Vec<Value>>>()
            };
            let _is_sent = sender.send_blocking(exchange()).is_ok();
        });
        self.context.executor().allow_parking();
        let answers = self.context.foreground_executor().block_test(receiver.recv()).map_err(io::Error::other)?;
        let _joined = worker.join();
        self.settle();
        answers
    }
}

/// Returns the last part of the path `name`.
fn file_name(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// Returns whether `result`, the result of a tool or the answer of a connection, says that the file is outside the agent's folders.
fn is_refused(result: &Value) -> bool {
    let message = result.get("message").or_else(|| result.pointer("/body/outcome/message")).and_then(Value::as_str);
    message.is_some_and(|text| text.contains(REFUSAL))
}

/// Returns the line with which a connection says once, right after the token, which folders its agent was given.
fn connecting(folders: &[&str]) -> Value {
    json!({ "type": "connect", "body": { "folders": folders } })
}

/// Returns the line that runs the command `command` with `arguments`.
fn running(command: &str, arguments: &Value) -> Value {
    json!({ "type": "runCommand", "body": { "command": command, "arguments": arguments } })
}

/// Removes the link `link`, not what it leads to.
///
/// # Errors
///
/// Returns why it could not be removed.
fn remove_link(link: &Path) -> io::Result<()> {
    if cfg!(windows) { fs::remove_dir(link) } else { fs::remove_file(link) }
}

/// Runs the command `id` with the arguments `pairs` over the connection of `agent` that is open already, without announcing anything.
fn run_for(shell: &FolderShell, agent: &Agent, id: &str, pairs: &[(&str, &str)]) -> Option<AutomationResponse> {
    let arguments = pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    let request = AutomationRequest::RunCommand { command: id.to_owned(), arguments };
    let client = agent.client.clone();
    let (sender, receiver) = async_channel::bounded(1);
    let worker = thread::spawn(move || {
        let _is_sent = sender.send_blocking(client.send(request)).is_ok();
    });
    shell.context.executor().allow_parking();
    let response = shell.context.foreground_executor().block_test(receiver.recv()).ok()?.ok();
    let _joined = worker.join();
    shell.settle();
    response
}

/// Returns whether `response` says that the file is outside the agent's folders.
fn is_refused_response(response: Option<&AutomationResponse>) -> bool {
    matches!(response, Some(AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } }) if message.contains(REFUSAL))
}

/// Puts a line into the output and an entry into the Error List for each of the files `names`, and returns the entries' ids in the same order.
///
/// # Errors
///
/// Returns the name that something else has already, or that an entry is not listed.
fn add_messages(shell: &FolderShell, names: &[&str]) -> Result<Vec<String>, &'static str> {
    let (output, source) =
        shell.context.update(|app| Ok::<_, &'static str>((OutputService::register(app, "Example")?, ErrorListService::source(app, "Example")?)))?;
    for name in names {
        let path = shell.path(name);
        output.append([OutputEntry {
            text: (*name).to_owned(),
            project_number: None,
            message: Some(OutputMessage { severity: Severity::Error, place: Some(FilePlace { path: path.clone(), line: 1, column: None }) }),
        }]);
        source.add(ErrorListEntry {
            severity: Severity::Error,
            code: None,
            description: (*name).to_owned(),
            project: None,
            place: Some(EntryPlace { path, start: Some(SourcePosition { line: 1, column: None }), end: None }),
            tool: None,
            help_address: None,
            explanation: None,
        });
    }
    source.publish();
    shell.settle();
    let listed = shell.state("error-list.entries").get("entries").and_then(Value::as_array).cloned().unwrap_or_default();
    let id_of = |name: &str| listed.iter().find(|entry| entry.get("description") == Some(&json!(name))).and_then(|entry| entry.get("id")).map(Value::to_string);
    names.iter().map(|name| id_of(name)).collect::<Option<Vec<_>>>().ok_or("an entry is missing")
}

/// Covers MCPOPTIONS-059, "it does not matter how the file was named": a node that links to a file elsewhere, an entry of the Error List and a line of the
/// output open what is in the agent's folders, and nothing else. A person can open everything.
#[test]
fn serve_mcp_when_an_agent_points_at_a_file_should_open_it_only_in_its_folders() {
    for (index, (name, is_allowed)) in [(INSIDE, true), (GIVEN, true), (OUTSIDE, false)].into_iter().enumerate() {
        // Arrange
        let shell = FolderShell::new().expect("the workbench opens");
        let agent = shell.agent(&["given"]);
        let entries = add_messages(&shell, &[INSIDE, GIVEN, OUTSIDE]).expect("the messages are new");
        let node = shell.node(name);
        let entry = entries.get(index).cloned().unwrap_or_default();
        let line = index.to_string();
        let ways = [("solution-explorer.open", "node", node), ("error-list.open-entry", "entry", entry), ("output.go-to-message", "line", line)];

        for (id, parameter, value) in ways {
            // Act
            let (result, is_error) = shell.call_one(&agent, &format!("command_{}", id.replace('.', "_")), json!({ parameter: value }));

            // Assert
            let case = format!("{id}, {name}: {result}");
            assert_eq!((shell.document(name).is_some(), is_error), (is_allowed, !is_allowed), "{case}");
            assert_eq!(is_refused(&result), !is_allowed, "{case}");
            shell.run(id, &[(parameter, &value)]);
            assert!(shell.document(name).is_some(), "a person can open it: {case}");
            shell.run("window.close-document", &[]);
        }
    }
}

/// Covers MCPOPTIONS-059, "where it opens, changes or saves a file": a document outside that the user has opened can be read, but an agent does not edit it,
/// undo in it or save it, and Save All says which one it left out. The user can.
#[test]
fn serve_mcp_when_an_agent_changes_a_document_outside_its_folders_should_refuse() {
    // Arrange
    let shell = FolderShell::new().expect("the workbench opens");
    let agent = shell.agent(&["given"]);
    shell.open_and_change(GIVEN, "changed ");
    shell.open_and_change(OUTSIDE, "changed ");
    let before = shell.content(OUTSIDE);

    for (tool, arguments) in [
        ("command_editor_insert-text", json!({ "text": "by an agent " })),
        ("command_editor_delete-word-forward", json!({})),
        ("command_edit_undo", json!({})),
        ("command_edit_undo-steps", json!({ "count": "1" })),
        ("command_file_save", json!({})),
    ] {
        // Act
        let (result, is_error) = shell.call_one(&agent, tool, arguments);

        // Assert
        assert!(is_error && is_refused(&result), "{tool}: {result}");
        assert_eq!(shell.content(OUTSIDE), before, "{tool}: {result}");
    }
    let saved = shell.call(&agent, &[("command_file_save-all", json!({})), ("state_shell_documents", json!({}))]);
    let said = format!("{saved:?} {}", shell.state("shell.status-bar"));
    assert_eq!(shell.content(GIVEN).on_disk, Some(format!("changed {TEXT}")), "{said}");
    assert_eq!(shell.content(OUTSIDE), before, "{said}");
    assert!(shell.state("shell.status-bar").to_string().contains(file_name(OUTSIDE)), "{said}");
    assert!(saved.get(1).is_some_and(|(documents, _)| documents.to_string().contains("changed alpha beta")), "it can be read: {said}");
    shell.run("file.save", &[]);
    assert_eq!(shell.content(OUTSIDE).on_disk, before.text, "a person can save it");
}

/// Covers MCPOPTIONS-059 for the answer Save: closing a document outside would lose what the agent may not save, so nothing happens.
#[test]
fn serve_mcp_when_an_agent_answers_that_a_document_outside_is_saved_should_leave_it_open_and_unsaved() {
    // Arrange
    let shell = FolderShell::new().expect("the workbench opens");
    let agent = shell.agent(&["given"]);
    shell.open_and_change(OUTSIDE, "changed ");
    let before = shell.content(OUTSIDE);
    shell.run("window.close-document", &[]);
    let question = shell.state("shell.question").get("id").map_or_default(Value::to_string);

    // Act
    let result = shell.call_one(&agent, "command_window_answer-question", json!({ "question": question, "answer": "save" }));

    // Assert
    assert_ne!(question, "null", "the user is asked");
    assert_eq!(shell.content(OUTSIDE), before, "{result:?}");
}

/// Covers OUTSIDE-105, MCPOPTIONS-055 and MCPOPTIONS-059 for the answer Load from Disk, which replaces the text only after the answer has returned: the
/// document in the agent's folders gets the text of the disk, the one outside keeps the user's unsaved changes, and the result of the answer says which file
/// was left alone and why.
#[test]
fn serve_mcp_when_an_agent_answers_load_from_disk_should_leave_a_document_outside_its_folders_as_it_is() {
    // Arrange
    let shell = FolderShell::new().expect("the workbench opens");
    shell.let_agents_discard_unsaved_work().expect("the user switches the permission on");
    let agent = shell.agent(&["given"]);
    let _window = shell.open_quiet_window().expect("the main window opens");
    for name in [GIVEN, OUTSIDE] {
        shell.open_and_change(name, "changed ");
        fs::write(shell.path(name), WRITTEN_BY_ANOTHER_PROGRAM).expect("another program writes the file");
    }
    let before = shell.content(OUTSIDE);
    shell.follow_changes(&[GIVEN, OUTSIDE]);
    let question = shell.state("shell.question");
    let number = question.get("id").map_or_default(Value::to_string);

    // Act
    let (result, is_error) = shell.call_one(&agent, "command_window_answer-question", json!({ "question": number, "answer": "load" }));

    // Assert
    let case = format!("the question: {question}, the result: {result}");
    assert_eq!((question.get("kind"), question.get("itemCount")), (Some(&json!("documents.changed-on-disk")), Some(&json!(2))), "{case}");
    assert_eq!(shell.content(OUTSIDE), before, "the user's unsaved changes are gone; {case}");
    let given = shell.content(GIVEN);
    assert_eq!((given.text.as_deref(), given.is_dirty), (Some(WRITTEN_BY_ANOTHER_PROGRAM), Some(false)), "the agent may load it; {case}");
    let told = result.get("statusMessage").and_then(Value::as_str).unwrap_or_default();
    let names = [GIVEN, OUTSIDE].map(|name| told.contains(file_name(name)));
    assert_eq!((is_error, names, told.contains(REFUSAL)), (false, [false, true], true), "the agent is told which file was left alone and why; {case}");
}

/// Covers MCPOPTIONS-059 for a desktop Rustide: the folders are said once, right after the token. Nothing that is sent later changes them, whether folders were
/// said before or not. Who says nothing may use the solution's folder only.
#[test]
fn listen_for_automation_when_folders_are_announced_should_take_them_only_as_the_first_thing() {
    // Arrange
    let shell = FolderShell::new().expect("the workbench opens");
    let endpoint = listen_for_automation(shell.client.clone()).expect("a loopback port can be opened");
    let [given, outside, missing] = ["given", "outside", "not-there"].map(|name| shell.argument(name));
    let open = |name: &str| running("file.open-file", &json!({ "path": shell.argument(name) }));
    let cases = [
        ("announced", vec![connecting(&[&given]), open(GIVEN), open(INSIDE), open(OUTSIDE)], vec!["connected", "opened", "opened", "refused"]),
        (
            "announced twice",
            vec![connecting(&[&given]), connecting(&[&given, &outside]), connecting(&[&given]), open(GIVEN), open(OUTSIDE)],
            vec!["connected", "error", "error", "opened", "refused"],
        ),
        (
            "announced after a request",
            vec![json!({ "type": "listStates" }), connecting(&[&given]), open(INSIDE), open(GIVEN)],
            vec!["states", "error", "opened", "refused"],
        ),
        ("not announced", vec![open(INSIDE), open(GIVEN), open(OUTSIDE)], vec!["opened", "refused", "refused"]),
        ("announced without folders", vec![connecting(&[]), open(INSIDE), open(GIVEN)], vec!["connected", "opened", "refused"]),
        ("a folder that is no full path", vec![connecting(&["given"]), open(INSIDE), open(GIVEN)], vec!["error", "opened", "refused"]),
        ("one folder that is not there", vec![connecting(&[&given, &missing]), open(INSIDE), open(GIVEN)], vec!["error", "opened", "refused"]),
        (
            "announced again after an error",
            vec![connecting(&[&missing]), connecting(&[&given]), open(INSIDE), open(GIVEN)],
            vec!["error", "error", "opened", "refused"],
        ),
    ];

    for (case, lines, expected) in cases {
        // Act
        let answers = shell.send_lines(&endpoint, &lines).expect("the listener answers");

        // Assert
        let kinds: Vec<&str> = answers
            .iter()
            .map(|answer| match answer.pointer("/body/outcome/kind").and_then(Value::as_str) {
                Some("completed") => "opened",
                Some(_) if is_refused(answer) => "refused",
                Some(other) => other,
                None => answer.get("type").and_then(Value::as_str).unwrap_or("?"),
            })
            .collect();
        assert_eq!(kinds, expected, "case: {case}, answers: {answers:?}");
        for name in [INSIDE, GIVEN, OUTSIDE] {
            if shell.document(name).is_some() {
                shell.run("window.close-document", &[("path", &shell.argument(name))]);
            }
        }
    }
}

/// Covers MCPOPTIONS-059, "the folder of the open solution, whichever is open at that moment": another solution brings its own folder and takes the other one
/// away, also for a document that is still open. Without a solution, only the folders given on the command line are left.
#[test]
fn listen_for_automation_when_another_solution_is_opened_should_follow_it() {
    // Arrange
    let shell = FolderShell::new().expect("the workbench opens");
    let endpoint = listen_for_automation(shell.client.clone()).expect("a loopback port can be opened");
    let given = shell.argument("given");
    let edit = |name: &str| running("editor.insert-text", &json!({ "text": "x", "path": shell.argument(name) }));
    for name in [INSIDE, GIVEN, OTHER] {
        shell.run("file.open-file", &[("path", &shell.argument(name))]);
    }
    let lines = [connecting(&[&given]), edit(INSIDE), edit(GIVEN), edit(OTHER)];

    // Act
    let with_the_first = shell.send_lines(&endpoint, &lines).expect("the listener answers");
    // The commands of a person would close the documents (RECENTSLN-008), so this goes past them.
    start_with_solution(&shell.context, &shell.workbench, &shell.path("other/Other.slnx"));
    let with_the_other = shell.send_lines(&endpoint, &lines).expect("the listener answers");
    shell.context.update(|app| shell.workbench.solution.update(app, SolutionService::close));
    let without = shell.send_lines(&endpoint, &lines).expect("the listener answers");

    // Assert
    let refused = |answers: &[Value]| answers.iter().skip(1).map(is_refused).collect::<Vec<_>>();
    assert_eq!(refused(&with_the_first), [false, false, true], "{with_the_first:?}");
    assert_eq!(refused(&with_the_other), [true, false, false], "{with_the_other:?}");
    assert_eq!(refused(&without), [true, false, true], "{without:?}");
}

/// Covers MCPOPTIONS-059, "belong to its connection": two agents that are connected at the same time have their own folders only, also in a document that the
/// other one has opened.
#[test]
fn serve_mcp_when_two_agents_are_connected_should_keep_their_folders_apart() {
    // Arrange
    let shell = FolderShell::new().expect("the workbench opens");
    let agents = [(shell.agent(&["given"]), GIVEN, OUTSIDE), (shell.agent(&["outside"]), OUTSIDE, GIVEN)];
    for (agent, _, _) in &agents {
        shell.call(agent, &[("state_shell_documents", json!({}))]);
    }

    for (agent, own, others) in &agents {
        // Act
        let opened = shell.call_one(agent, "command_solution-explorer_open", json!({ "node": shell.node(own) }));
        let refused = shell.call_one(agent, "command_solution-explorer_open", json!({ "node": shell.node(others) }));
        shell.run("file.open-file", &[("path", &shell.argument(others))]);
        let before = shell.content(others);
        let edited = shell.call_one(agent, "command_editor_insert-text", json!({ "text": "by an agent " }));

        // Assert
        assert!(!opened.1 && shell.document(own).is_some(), "{own}: {opened:?}");
        assert!(is_refused(&refused.0), "{others}: {refused:?}");
        assert!(is_refused(&edited.0), "{others}: {edited:?}");
        assert_eq!(shell.content(others), before, "{others}");
        // Any agent may go to a document that is open, so the next one starts without any.
        for _ in [own, others] {
            shell.run("window.close-document", &[]);
        }
        assert_eq!(shell.state("shell.documents").get("documents"), Some(&json!([])), "{own}");
    }
}

/// Covers MCPOPTIONS-059 and AGENTS.md rule 63 for a link in an allowed folder that leads out. Only the disk can tell, so an agent may be refused at once or
/// when the file was looked at; it neither gets to see the text nor changes the file, also when the user has opened it through the link.
#[test]
fn serve_mcp_when_a_link_leads_out_of_the_folders_should_not_show_or_change_what_is_there() {
    // Arrange
    let shell = FolderShell::new().expect("the workbench opens");
    let agent = shell.agent(&["given"]);

    // Act
    let opening = shell.call_one(&agent, "command_solution-explorer_open", json!({ "node": shell.node(LINKED) }));
    let shown = shell.state("shell.documents").to_string();
    shell.run("file.open-file", &[("path", &shell.argument(LINKED))]);
    let editing = shell.call_one(&agent, "command_editor_insert-text", json!({ "text": "by an agent " }));
    let after_editing = shell.content(LINKED).text;
    shell.run("editor.insert-text", &[("text", "by the user ")]);
    let saving = shell.call(&agent, &[("command_file_save", json!({})), ("command_file_save-all", json!({}))]);

    // Assert
    assert!(!shown.contains("gamma"), "{opening:?}, shown: {shown}");
    assert_eq!(after_editing.as_deref(), Some(TEXT), "{editing:?}");
    let content = shell.content(LINKED);
    assert_eq!((content.is_dirty, content.on_disk.as_deref()), (Some(true), Some(TEXT)), "{saving:?}");
}

/// Covers MCPOPTIONS-059 for a folder that is itself given by the name of a link: what counts is where it leads.
#[test]
fn serve_mcp_when_a_given_folder_is_a_link_should_allow_what_is_in_it() {
    // Arrange
    let shell = FolderShell::new().expect("the workbench opens");
    link_folder(&shell.path("given"), &shell.path("shortcut")).expect("the folder can be linked");
    let agent = shell.agent(&["shortcut"]);

    // Act
    let allowed = shell.call_one(&agent, "command_solution-explorer_open", json!({ "node": shell.node(GIVEN) }));
    let refused = shell.call_one(&agent, "command_solution-explorer_open", json!({ "node": shell.node(OUTSIDE) }));

    // Assert
    assert!(!allowed.1 && shell.document(GIVEN).is_some(), "{allowed:?}");
    assert!(is_refused(&refused.0) && shell.document(OUTSIDE).is_none(), "{refused:?}");
}

/// Covers MCPOPTIONS-059 for a link that leads elsewhere later: the folder is the one that it led to when it was announced. Whoever can write in a given folder
/// cannot get another one that way.
#[test]
fn listen_for_automation_when_a_given_link_is_changed_later_should_keep_the_folder_it_led_to() {
    // Arrange
    let shell = FolderShell::new().expect("the workbench opens");
    let link = shell.path("shortcut");
    link_folder(&shell.path("given"), &link).expect("the folder can be linked");
    let agent = shell.agent(&["shortcut"]);
    shell.call(&agent, &[("state_shell_documents", json!({}))]);
    remove_link(&link).expect("the link can be removed");
    link_folder(&shell.path("outside"), &link).expect("the folder can be linked");

    // Act
    let given = run_for(&shell, &agent, "solution-explorer.open", &[("node", &shell.node(GIVEN))]);
    let outside = run_for(&shell, &agent, "solution-explorer.open", &[("node", &shell.node(OUTSIDE))]);

    // Assert
    assert!(shell.document(GIVEN).is_some(), "{given:?}");
    assert!(is_refused_response(outside.as_ref()) && shell.document(OUTSIDE).is_none(), "{outside:?}");
}

/// Covers MCPOPTIONS-059 for a feature that reads many files for an agent in the background, such as a search: it takes along what the agent may use while its
/// command runs, and asks on the other thread, also when the connection has ended meanwhile. A path outside its folders is refused by its name, also when a
/// link there leads into one of them (MCPOPTIONS-062).
#[test]
fn check_on_disk_when_the_access_was_taken_along_should_know_the_folders_of_the_agent() {
    // Arrange
    let shell = FolderShell::new().expect("the workbench opens");
    let taken: Rc<RefCell<Vec<FileAccess>>> = Rc::default();
    let takers = Rc::clone(&taken);
    let take: CommandHandler = Rc::new(move |_, app| {
        takers.borrow_mut().push(FileAccess::now(app));
        Ok(())
    });
    shell.context.update(|app| CommandDispatcher::register(app, Command::new(CommandId::new("test.read-files"), "Read Files"), Some(take))).expect("it is new");
    for folders in [&["given"][..], &["outside"], &[]] {
        shell.call(&shell.agent(folders), &[("command_test_read-files", json!({}))]);
    }
    shell.run("test.read-files", &[]);
    let names = [INSIDE, GIVEN, OUTSIDE, LINKED, "given/not-there-yet.txt"];
    let paths = names.map(|name| shell.path(name));

    // Act
    let accesses = taken.take();
    let answers =
        thread::spawn(move || accesses.iter().map(|access| paths.iter().map(|path| access.check_on_disk(path)).collect::<Vec<_>>()).collect::<Vec<_>>())
            .join()
            .expect("the thread ends well");

    // Assert
    let allowed: Vec<Vec<bool>> = answers.iter().map(|all| all.iter().map(Result::is_ok).collect()).collect();
    let expected = [[true, true, false, false, true], [true, false, true, false, false], [true, false, false, false, false], [true; 5]];
    assert_eq!(allowed, expected, "for agents with given, outside and no folder, and for a person; files: {names:?}");
    assert!(answers.iter().flatten().filter_map(|answer| answer.as_ref().err()).all(|message| message == REFUSAL), "{answers:?}");
}

/// Covers MCPOPTIONS-059 for what goes on after the connection has ended: it is still the agent's work, with the agent's limits, and not Rustide's own.
#[test]
fn end_when_work_of_the_agent_is_still_going_on_should_keep_its_limits() {
    // Arrange
    let shell = FolderShell::new().expect("the workbench opens");
    shell.open_and_change(LINKED, "by the user ");
    let agent = shell.agent(&["given"]);
    let asked = shell.call_one(&agent, "command_file_open-file", json!({}));
    let was_asked = shell.context.did_prompt_for_paths();
    let saving = shell.call_one(&agent, "command_file_save-all", json!({}));

    // Act
    drop(agent);
    shell.settle();
    let chosen = shell.path(OUTSIDE);
    if was_asked {
        shell.context.simulate_path_prompt_response(move |_| Some(vec![chosen]));
    }
    shell.settle();

    // Assert
    assert_eq!(shell.document(OUTSIDE), None, "in the dialog: {asked:?}");
    assert_eq!(shell.content(LINKED).on_disk.as_deref(), Some(TEXT), "{saving:?}");
}

/// Returns a value for the parameter `name` that most commands with it can work with.
fn sample_value(name: &str) -> &'static str {
    match name {
        "text" => "typed",
        "anchor" | "index" | "entry" => "0",
        "head" => "5",
        "percent" => "100",
        "toolWindow" => "solution-explorer",
        _ => "1",
    }
}

/// Covers MCPOPTIONS-059 for every command there is, so that one that is added later is covered too: what an agent runs without naming a file does not change
/// or save the document outside its folders that the user works in.
#[test]
fn answer_request_when_an_agent_runs_any_command_should_leave_a_document_outside_alone() {
    // Arrange
    let shell = FolderShell::new().expect("the workbench opens");
    shell.open_and_change(OUTSIDE, "one ");
    shell.run("editor.set-selection", &[("anchor", "0")]);
    shell.run("editor.insert-text", &[("text", "two ")]);
    shell.run("edit.undo", &[]);
    let commands = shell.context.read(|app| {
        let all = CommandDispatcher::commands(app).into_iter();
        all.filter(|command| CommandDispatcher::is_implemented(app, command.id)).collect::<Vec<_>>()
    });

    // Act
    let mut changing = Vec::new();
    for command in &commands {
        shell.run("window.activate-document", &[("path", &shell.argument(OUTSIDE))]);
        shell.run("editor.set-selection", &[("anchor", "0"), ("head", "3")]);
        let before = shell.content(OUTSIDE);
        let given = command.parameters.iter().filter(|parameter| parameter.is_required && parameter.kind != ParameterKind::Path);
        let arguments = given.map(|parameter| (parameter.name.to_owned(), sample_value(parameter.name).to_owned())).collect();
        let request = AutomationRequest::RunCommand { command: command.id.as_str().to_owned(), arguments };
        let response: AutomationResponse = shell.context.update(|app| answer_request(request, app));
        shell.settle();
        let question = shell.state("shell.question").get("id").cloned().unwrap_or_default();
        if !question.is_null() {
            shell.run("window.answer-question", &[("question", &question.to_string()), ("answer", "cancel")]);
        }
        if shell.content(OUTSIDE) != before {
            changing.push((command.id.as_str(), response));
        }
    }

    // Assert
    assert!(commands.len() > 100, "there are the commands of the whole workbench: {}", commands.len());
    assert_eq!(changing.iter().map(|(id, _)| *id).collect::<Vec<_>>(), Vec::<&str>::new());
}
