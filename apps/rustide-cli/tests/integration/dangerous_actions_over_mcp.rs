//! The behavior tests of AGENTS.md rule 63 and ADR 0006: what an agent may not do through MCP until the user turns it on, against a real workbench.

use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{ClipboardItem, TestAppContext};
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, StateRegistry, copy_to_clipboard, fixtures::with_mcp_on};
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionFileFixture};
use serde_json::{Value, json};

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, start_with_solution, tool_call, tool_result};

/// What a person copied in another program.
const SECRET: &str = "hunter2-secret";

/// The file of the session as the agent has changed it.
const CHANGED: &str = "changed first line\n";

/// The connection of an agent beside that of the session, whose own has a low number.
const OTHER_CONNECTION: AgentConnectionId = AgentConnectionId::new(u64::MAX);

/// A real workbench that an agent uses through MCP, with a file it has opened and changed but not saved.
struct AgentSession {
    /// The application.
    context: TestAppContext,
    /// The workbench, for what the person does in it.
    workbench: Workbench,
    /// The agent's connection.
    client: ChannelAutomationClient,
    /// The folder the agent may use, which holds the file.
    folder: tempfile::TempDir,
    /// The changed file.
    file: PathBuf,
}

impl AgentSession {
    /// Starts the workbench, and opens and changes the file through MCP.
    ///
    /// # Errors
    ///
    /// Returns why the workbench or the file could not be set up.
    fn with_changed_file() -> Result<Self, String> {
        let context = TestAppContext::single();
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let file = folder.path().join("Notes.txt");
        fs::write(&file, "first line\n").map_err(|error| error.to_string())?;
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).map_err(|error| error.to_string())?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        let session = Self { context, workbench, client, folder, file };
        let path = session.file.display().to_string();
        session.call(&[("command_file_open-file", json!({ "path": path }))]);
        let changed =
            session.call(&[("command_editor_set-selection", json!({ "anchor": "0" })), ("command_editor_insert-text", json!({ "text": "changed " }))]);
        if changed.iter().any(|(_, is_error)| *is_error) {
            return Err(format!("the file could not be changed: {changed:?}"));
        }
        Ok(session)
    }

    /// Calls the tools `calls`, each with its arguments, one after the other in one MCP session, and returns each result and whether it is an error.
    fn call(&self, calls: &[(&str, Value)]) -> Vec<(Value, bool)> {
        self.responses(calls).iter().map(|response| tool_result(Some(response))).collect()
    }

    /// Calls the tools `calls` as [`Self::call`] does, and returns the whole responses.
    fn responses(&self, calls: &[(&str, Value)]) -> Vec<Value> {
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
        let mut messages = vec![initialize, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })];
        messages.extend((2..).zip(calls).map(|(id, (name, arguments))| tool_call(id, name, arguments)));
        let mut responses = mcp_session(&self.context, &self.client, vec![self.folder.path().to_path_buf()], &messages);
        self.context.run_until_parked();
        responses.drain(..1.min(responses.len()));
        responses
    }

    /// Puts `text` on the clipboard, as another program does.
    fn copy_elsewhere(&self, text: &str) {
        self.context.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
    }

    /// Returns the text on the clipboard.
    fn clipboard(&self) -> Option<String> {
        self.context.read_from_clipboard().and_then(|item| item.text())
    }

    /// Returns the text of the open document.
    fn text(&self) -> Option<String> {
        self.context.read(|app| StateRegistry::read(app, "shell.documents"))?.pointer("/documents/0/state/text")?.as_str().map(str::to_owned)
    }

    /// Returns the names of the states that show `text` somewhere.
    fn states_with(&self, text: &str) -> Vec<&'static str> {
        self.context.read(|app| {
            let shows_it = |id: &str| StateRegistry::read(app, id).is_some_and(|value| value.to_string().contains(text));
            StateRegistry::states(app).into_iter().map(|(id, _)| id).filter(|id| shows_it(id)).collect()
        })
    }

    /// Returns another agent with a connection of its own, which was given `folder` when it connected.
    fn agent_with(&self, folder: &Path) -> CommandOrigin {
        let place = FolderPlace::new(folder).follow();
        self.context.update(|app| AgentFolders::give(app, OTHER_CONNECTION, vec![place]));
        CommandOrigin::Agent(Some(OTHER_CONNECTION))
    }

    /// Pastes for `origin` with all permissions on.
    fn paste_for(&self, origin: CommandOrigin) -> CommandOutcome {
        let paste = |app: &mut gpui::App| CommandDispatcher::run(CommandId::new("edit.paste"), &CommandArguments::default(), app);
        let outcome = self.context.update(|app| {
            let all = CommandDispatcher::permissions(app).iter().map(|permission| permission.name).collect();
            CommandDispatcher::run_with_permissions(app, origin, all, paste)
        });
        self.context.run_until_parked();
        outcome
    }
}

/// Returns the number of the question that `result`, the result of a command that asks, says is open.
pub(crate) fn asked_question(result: Option<&(Value, bool)>) -> Option<String> {
    let (outcome, _) = result.filter(|(outcome, is_error)| !is_error && outcome.get("kind") == Some(&json!("asked")))?;
    outcome.get("question").and_then(Value::as_u64).map(|question| question.to_string())
}

/// Returns the number of the question that `state`, the state `shell.question`, shows.
fn question_number(state: &Value) -> Option<String> {
    state.get("id").and_then(Value::as_u64).map(|question| question.to_string())
}

/// Returns whether `state`, the result of reading the `shell.question` state, shows no open question.
fn is_no_question_open(state: Option<&(Value, bool)>) -> bool {
    state.is_some_and(|(question, is_error)| !is_error && question.get("id") == Some(&Value::Null))
}

/// Returns whether `result` is the refusal of a command that needs the permission `name`.
pub(crate) fn is_refused(result: Option<&(Value, bool)>, name: &str) -> bool {
    result.is_some_and(|(value, is_error)| {
        let message = value.get("message").and_then(Value::as_str).unwrap_or_default();
        *is_error && message.contains(name) && message.contains("did not run") && message.contains("Only the user can turn")
    })
}

/// Covers ADR 0006, points 2 to 4, EDITOR-121, QUESTION-062 and QUESTION-063: an agent cannot answer Don't Save, and the question stays open for Save and
/// Cancel.
#[test]
fn serve_mcp_when_an_agent_answers_dont_save_should_refuse_and_leave_the_prompt_open() {
    // Arrange
    let session = AgentSession::with_changed_file().expect("the session can be set up");
    let path = session.file.display().to_string();
    let asked = session.call(&[("command_window_close-document", json!({ "path": path })), ("state_shell_question", json!({}))]);
    let question = asked_question(asked.first()).expect("closing a changed document asks");

    // Act
    let results = session.call(&[
        ("command_window_answer-question", json!({ "question": question, "answer": "dont-save" })),
        ("state_shell_question", json!({})),
        ("command_window_answer-question", json!({ "question": question, "answer": "cancel" })),
        ("state_shell_question", json!({})),
        ("state_shell_documents", json!({})),
    ]);

    // Assert
    assert!(asked.get(1).is_some_and(|(prompt, _)| question_number(prompt).as_ref() == Some(&question)), "{asked:?}");
    let can_agent_give = |index: usize| asked.get(1).and_then(|(prompt, _)| prompt.pointer(&format!("/answers/{index}/canAgentGive")));
    assert_eq!([0, 1, 2].map(can_agent_give), [Some(&json!(true)), Some(&json!(false)), Some(&json!(true))], "{asked:?}");
    assert!(is_refused(results.first(), "Discard Unsaved Work"), "{results:?}");
    assert_eq!(results.get(1), asked.get(1), "the prompt is still open as it was");
    assert_eq!(results.get(2).map(|(_, is_error)| *is_error), Some(false), "cancel: {results:?}");
    assert!(is_no_question_open(results.get(3)), "{results:?}");
    assert_eq!(results.get(4).and_then(|(documents, _)| documents.pointer("/documents/0/isDirty")), Some(&json!(true)), "{results:?}");
    assert_eq!(fs::read_to_string(&session.file).ok().as_deref(), Some("first line\n"));
}

/// Covers ADR 0006, points 2 and 3: other spellings of the dangerous answer do not get through either.
#[test]
fn serve_mcp_when_an_agent_writes_dont_save_differently_should_not_discard_anything() {
    // Arrange
    let session = AgentSession::with_changed_file().expect("the session can be set up");
    let path = session.file.display().to_string();
    let asked = session.call(&[("command_window_close-document", json!({ "path": path }))]);
    let question = asked_question(asked.first()).expect("closing a changed document asks");

    for answer in ["DONT-SAVE", "Dont-Save", " dont-save", "dont-save ", "dont_save", "don't save", ""] {
        // Act
        let results = session.call(&[
            ("command_window_answer-question", json!({ "question": question, "answer": answer })),
            ("state_shell_documents", json!({})),
            ("state_shell_question", json!({})),
        ]);

        // Assert
        assert_eq!(results.first().map(|(_, is_error)| *is_error), Some(true), "answer: {answer:?}");
        assert_eq!(results.get(1).and_then(|(documents, _)| documents.pointer("/documents/0/isDirty")), Some(&json!(true)), "answer: {answer:?}");
        assert!(results.get(2).is_some_and(|(prompt, _)| question_number(prompt).as_ref() == Some(&question)), "answer: {answer:?}");
    }
}

/// Covers ADR 0006, points 2 and 3: an agent cannot close the program, and the user is not asked anything.
#[test]
fn serve_mcp_when_an_agent_exits_rustide_should_refuse_and_ask_nothing() {
    // Arrange
    let mut session = AgentSession::with_changed_file().expect("the session can be set up");
    let has_quit = Rc::new(Cell::new(false));
    let quit = Rc::clone(&has_quit);
    session.context.on_quit(move || quit.set(true));

    // Act
    let results = session.call(&[("command_file_exit", json!({})), ("state_shell_question", json!({}))]);

    // Assert
    assert!(is_refused(results.first(), "Exit Rustide"), "{results:?}");
    assert!(is_no_question_open(results.get(1)), "no question opened: {results:?}");
    assert!(!has_quit.get());
}

/// Covers ADR 0006, points 1 to 3, and MCPOPTIONS-022 (operator, 2026-12-18): an agent cannot open a solution, not even one in a folder it may use. Nothing
/// opens, and the solution the person has open stays open.
#[test]
fn serve_mcp_when_an_agent_opens_a_solution_should_refuse_and_keep_the_open_one() {
    // Arrange
    let session = AgentSession::with_changed_file().expect("the session can be set up");
    let mut solution_fixture = SolutionFileFixture::default();
    let person_solution = solution_fixture.create();
    let agent_solution = session.folder.path().join("Agent.slnx");
    fs::write(&agent_solution, "<Solution />\n").expect("the solution file can be written");
    let opening = [
        ("command_file_open-project-solution", json!({ "path": agent_solution.display().to_string() })),
        ("command_file_open-project-solution", json!({})),
        ("state_workspace_solution", json!({})),
    ];

    // Act
    let without_solution = session.call(&opening);
    start_with_solution(&session.context, &session.workbench, person_solution.path());
    let before = session.call(&[("state_workspace_solution", json!({}))]);
    let beside_open_one = session.call(&opening);
    let after = session.call(&[("state_workspace_solution", json!({}))]);

    // Assert
    for results in [&without_solution, &beside_open_one] {
        assert!(is_refused(results.first(), "Open Solutions"), "{results:?}");
        assert!(is_refused(results.get(1), "Open Solutions"), "without a path: {results:?}");
    }
    assert_eq!(without_solution.get(2), Some(&(Value::Null, false)), "nothing opened");
    let person_path = json!(person_solution.path().display().to_string());
    assert_eq!(before.first().and_then(|(solution, _)| solution.get("path")), Some(&person_path), "{before:?}");
    assert_eq!(beside_open_one.get(2), before.first(), "the open solution stays");
    assert_eq!(after, before);
    assert!(!session.context.did_prompt_for_paths(), "the person is not asked for a file");
}

/// Covers ADR 0006, point 6: the list of tools an agent reads says what it may not do.
#[test]
fn serve_mcp_when_an_agent_lists_the_tools_should_say_which_are_off() {
    // Arrange
    let session = AgentSession::with_changed_file().expect("the session can be set up");
    let messages = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
    ];

    // Act
    let responses = mcp_session(&session.context, &session.client, Vec::new(), &messages);

    // Assert
    let tools = responses.get(1).and_then(|response| response.pointer("/result/tools")).and_then(Value::as_array).cloned().unwrap_or_default();
    let description = |name: &str| {
        let tool = tools.iter().find(|tool| tool.get("name") == Some(&json!(name)));
        tool.and_then(|tool| tool.get("description")).and_then(Value::as_str).unwrap_or_default().to_owned()
    };
    let open = description("command_file_open-project-solution");
    let (exit, answer, save) = (description("command_file_exit"), description("command_window_answer-question"), description("command_file_save"));
    let paste = description("command_edit_paste");
    assert!(exit.contains("Exit Rustide") && exit.contains("is off"), "exit: {exit}");
    assert!(open.contains("Open Solutions") && open.contains("is off"), "open: {open}");
    assert!(paste.contains("Read the Clipboard") && paste.contains("is off"), "paste: {paste}");
    assert!(answer.contains("shell.question") && answer.contains("permission"), "what an answer needs depends on the question: {answer}");
    assert!(!save.is_empty() && !save.contains("permission"), "save: {save}");
}

/// Covers QUESTION-062, QUESTION-063 and ADR 0006, point 4: the person is asked before Rustide exits, and an agent can neither save and exit nor discard and
/// exit, because both end in closing Rustide. It can give Cancel.
#[test]
fn serve_mcp_when_an_agent_answers_the_question_before_exiting_should_refuse_naming_exit_rustide() {
    for (answer, needed) in [("save", ["Exit Rustide"].as_slice()), ("dont-save", &["Discard Unsaved Work", "Exit Rustide"])] {
        // Arrange
        let session = AgentSession::with_changed_file().expect("the session can be set up");
        session.context.update(|app| CommandDispatcher::run(CommandId::new("file.exit"), &CommandArguments::default(), app));
        session.context.run_until_parked();
        let asked = session.call(&[("state_shell_question", json!({}))]);
        let question = asked.first().and_then(|(state, _)| question_number(state)).expect("the person is asked");

        // Act
        let results = session.call(&[
            ("command_window_answer-question", json!({ "question": question, "answer": answer })),
            ("state_shell_question", json!({})),
            ("state_shell_documents", json!({})),
            ("command_window_answer-question", json!({ "question": question, "answer": "cancel" })),
            ("state_shell_question", json!({})),
        ]);

        // Assert
        assert!(needed.iter().all(|name| is_refused(results.first(), name)), "{answer}: {results:?}");
        assert_eq!(results.get(1), asked.first(), "{answer}: the question is still open as it was");
        assert_eq!(asked.first().and_then(|(state, _)| state.get("causedBy")), Some(&json!("user")), "{answer}");
        assert_eq!(results.get(2).and_then(|(documents, _)| documents.pointer("/documents/0/isDirty")), Some(&json!(true)), "{answer}: {results:?}");
        assert_eq!(fs::read_to_string(&session.file).ok().as_deref(), Some("first line\n"), "{answer}: nothing was saved");
        assert_eq!(results.get(3).map(|(_, is_error)| *is_error), Some(false), "{answer}: cancel: {results:?}");
        assert!(is_no_question_open(results.get(4)), "{answer}: {results:?}");
    }
}

/// Covers QUESTION-065: when an agent that caused a question goes away without an answer, the question gets its way out: the document stays open and changed.
/// The question of a person stays.
#[test]
fn serve_mcp_when_the_agent_that_caused_a_question_goes_away_should_cancel_it() {
    for (is_caused_by_agent, is_expected_open) in [(true, false), (false, true)] {
        // Arrange
        let session = AgentSession::with_changed_file().expect("the session can be set up");
        let path = session.file.display().to_string();
        if is_caused_by_agent {
            session.call(&[("command_window_close-document", json!({ "path": path }))]);
        } else {
            session.context.update(|app| CommandDispatcher::run(CommandId::new("window.close-document"), &CommandArguments::default(), app));
        }
        let before = session.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
        let AgentSession { context, client, file, .. } = session;

        // Act
        drop(client);
        context.run_until_parked();

        // Assert
        let after = context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default();
        assert_eq!(before.get("causedBy"), Some(&json!(if is_caused_by_agent { "agent" } else { "user" })), "{before}");
        assert_eq!(after.get("id").is_some_and(|id| !id.is_null()), is_expected_open, "{after}");
        let documents = context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
        assert_eq!(documents.pointer("/documents/0/isDirty"), Some(&json!(true)), "{documents}");
        assert_eq!(fs::read_to_string(&file).ok().as_deref(), Some("first line\n"));
    }
}

/// Covers MCPOPTIONS-060 and MCPOPTIONS-043: an agent can paste in no way without Read the Clipboard, also not with a command that does nothing yet. Nothing
/// changes, and neither an answer nor a state shows what is on the clipboard, which a person could have copied in another program.
#[test]
fn serve_mcp_when_an_agent_pastes_should_refuse_and_show_nothing_of_the_clipboard() {
    // Arrange
    let session = AgentSession::with_changed_file().expect("the session can be set up");
    session.copy_elsewhere(SECRET);
    let path = session.file.display().to_string();

    for (tool, arguments) in [
        ("command_edit_paste", json!({})),
        ("command_edit_paste", json!({ "path": path })),
        ("command_edit_show-clipboard-history", json!({})),
        ("command_edit_paste-from-clipboard-history", json!({ "entry": "1" })),
        ("command_edit_close-clipboard-history", json!({})),
        ("command_solution-explorer_paste", json!({})),
    ] {
        // Act
        let results = session.call(&[(tool, arguments.clone()), ("state_shell_documents", json!({})), ("state_shell_status-bar", json!({}))]);

        // Assert
        assert!(is_refused(results.first(), "Read the Clipboard"), "{tool} {arguments}: {results:?}");
        assert!(!format!("{results:?}").contains(SECRET), "{tool} {arguments}: {results:?}");
        assert_eq!(session.states_with(SECRET), Vec::<&str>::new(), "{tool} {arguments}");
        assert_eq!(session.text().as_deref(), Some(CHANGED), "{tool} {arguments}");
    }
    assert_eq!(session.clipboard().as_deref(), Some(SECRET), "the clipboard stays as it is");
}

/// Covers MENUBAR-064 and MCPOPTIONS-060: what a person copied in Rustide is in the history, of which an agent without the permission reads nothing in any
/// state and in no answer.
#[test]
fn serve_mcp_when_a_person_copied_a_secret_should_withhold_the_clipboard_history() {
    // Arrange
    let session = AgentSession::with_changed_file().expect("the session can be set up");
    session.context.read(|app| copy_to_clipboard(ClipboardItem::new_string(SECRET.to_owned()), app));

    // Act
    let results = session.call(&[("state_edit_clipboard-history", json!({})), ("command_edit_show-clipboard-history", json!({}))]);

    // Assert
    let told = format!("{results:?}");
    assert!(told.contains("Withheld from AI agents") && told.contains("Read the Clipboard") && !told.contains(SECRET), "{told}");
    assert_eq!(session.states_with(SECRET), ["edit.clipboard-history"], "no other state has it, for a person either");
    let of_person = session.context.read(|app| StateRegistry::read(app, "edit.clipboard-history")).unwrap_or_default();
    assert_eq!(of_person.pointer("/entries/0/text"), Some(&json!(SECRET)));
}

/// Covers MENUBAR-069 and AGENTS.md rules 62 and 63: an agent inserts a file of its folder through MCP, and none from outside.
#[test]
fn serve_mcp_when_an_agent_inserts_a_file_should_stay_in_its_folder() {
    // Arrange
    let session = AgentSession::with_changed_file().expect("the session can be set up");
    let outside = tempfile::tempdir().expect("a temporary folder can be created");
    let (inner, outer) = (session.folder.path().join("Insert.txt"), outside.path().join("Secret.txt"));
    fs::write(&inner, "inserted").expect("the file can be written");
    fs::write(&outer, SECRET).expect("the file can be written");

    // Act
    let results = session.call(&[
        ("command_edit_insert-file-as-text", json!({ "file": outer.display().to_string() })),
        ("command_edit_insert-file-as-text", json!({})),
        ("command_edit_insert-file-as-text", json!({ "file": inner.display().to_string() })),
    ]);

    // Assert
    let text = session.text().unwrap_or_default();
    assert_eq!((text.matches("inserted").count(), text.contains(SECRET)), (1, false), "{text}: {results:?}");
    assert!(!format!("{results:?}").contains(SECRET), "{results:?}");
}

/// Covers MCPOPTIONS-060: pasting works for a person, who needs nothing, and for an agent that has the permission and was given the folder of the file. The
/// text is then part of the document, where an agent can read it.
#[test]
fn run_for_when_a_person_or_an_agent_with_the_permission_pastes_should_insert_the_text() {
    for is_agent in [false, true] {
        // Arrange
        let session = AgentSession::with_changed_file().expect("the session can be set up");
        session.copy_elsewhere(SECRET);
        let origin = if is_agent { session.agent_with(session.folder.path()) } else { CommandOrigin::User };

        // Act
        let outcome = session.paste_for(origin);

        // Assert
        let read = session.call(&[("state_shell_documents", json!({}))]);
        assert_eq!(outcome, CommandOutcome::Completed, "{origin:?}");
        assert_eq!(session.text(), Some(CHANGED.replace("changed ", &format!("changed {SECRET}"))), "{origin:?}");
        assert!(format!("{read:?}").contains(SECRET), "{origin:?}: {read:?}");
        assert!(session.states_with(SECRET).contains(&"shell.documents"), "{origin:?}: the test would see it in a state");
    }
}

/// Covers MCPOPTIONS-059 and MCPOPTIONS-060: the permission to paste opens no way around the folders. An agent that has it, but was given another folder or
/// none, changes nothing in the document and learns nothing of the clipboard.
#[test]
fn run_for_when_an_agent_with_the_permission_pastes_outside_its_folders_should_refuse_and_change_nothing() {
    for has_another_folder in [true, false] {
        // Arrange
        let session = AgentSession::with_changed_file().expect("the session can be set up");
        session.copy_elsewhere(SECRET);
        let other_folder = tempfile::tempdir().expect("a temporary folder can be created");
        let origin = if has_another_folder { session.agent_with(other_folder.path()) } else { CommandOrigin::Agent(None) };

        // Act
        let outcome = session.paste_for(origin);

        // Assert
        let refusal = "This did not run. The file is outside the folders AI agents may use.";
        assert_eq!(outcome, CommandOutcome::Failed { message: refusal.to_owned() }, "{origin:?}");
        assert_eq!(session.text().as_deref(), Some(CHANGED), "{origin:?}");
        assert_eq!(session.states_with(SECRET), Vec::<&str>::new(), "{origin:?}");
    }
}

/// Covers MCPOPTIONS-060: an agent may copy and cut without any permission, which puts its text on the clipboard and shows nothing of what was there. It
/// cannot paste its own text either, because nobody can tell whose text it is.
#[test]
fn serve_mcp_when_an_agent_copies_or_cuts_should_do_it_without_a_permission() {
    for (tool, left) in [("command_edit_copy", CHANGED), ("command_edit_cut", " first line\n")] {
        // Arrange
        let session = AgentSession::with_changed_file().expect("the session can be set up");
        session.copy_elsewhere(SECRET);

        // Act
        let results = session.call(&[
            ("command_editor_set-selection", json!({ "anchor": "0", "head": "7" })),
            (tool, json!({})),
            ("command_edit_paste", json!({})),
            ("state_shell_documents", json!({})),
        ]);

        // Assert
        assert_eq!(results.get(1).map(|(_, is_error)| *is_error), Some(false), "{tool}: {results:?}");
        assert_eq!((session.clipboard().as_deref(), session.text().as_deref()), (Some("changed"), Some(left)), "{tool}");
        assert!(is_refused(results.get(2), "Read the Clipboard"), "{tool}: {results:?}");
        assert!(!format!("{results:?}").contains(SECRET), "{tool}: {results:?}");
    }
}
