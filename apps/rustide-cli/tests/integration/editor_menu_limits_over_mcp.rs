//! Tests of the limits of AI agents in the rows for lines of the editor's Git submenu, through MCP, against a real workbench and the installed Git
//! (specs/git/connections-to-other-features.md: GITLINK-046 and GITLINK-047; specs/options/mcp-page.md: MCPOPTIONS-041, MCPOPTIONS-043, MCPOPTIONS-054 and
//! MCPOPTIONS-059; AGENTS.md rule 63), and of what an agent reads of submenus without rows (specs/shell/not-implemented-marking.md: NOTDONE-007). The
//! repositories are the tests' own, with settings of their own, and the clipboard is that of the test.

use std::{
    fs, io,
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use gpui::{App, ClipboardItem, TestAppContext};
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::{GitServiceOptions, fixtures::TestRepository};
use rustide_platform::FolderWatch;
use rustide_testkit::link_folder;
use rustide_user_interface::{
    CommandDispatcher, DISCARD_UNSAVED_WORK, StateRegistry,
    fixtures::{expect_other_threads, switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp, with_mcp_on},
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Map, Value, json};

use crate::{
    dangerous_actions_over_mcp::is_refused,
    workbench_over_mcp::{mcp_session, open_solution_as_a_person, tool_call, tool_result},
};

/// The answer that lets Revert Selected Range go on when it asks before it reverts. [`LineSession::finish_revert`] is the only place that gives it.
const REVERT_ANSWER: &str = "undo";

/// Stages the selected lines.
pub(crate) const STAGE: &str = "git.stage-selected-range";

/// Reverts the selected lines.
pub(crate) const REVERT: &str = "git.revert-selected-range";

/// Copies the address of the selected lines.
const PERMALINK: &str = "git.copy-permalink";

/// The file in the folder of the solution, seen from the repository's top folder.
pub(crate) const FILE: &str = "app/Cart.cs";

/// The text of [`FILE`] in the last commit.
pub(crate) const COMMITTED: &str = "one\ntwo\nthree\nfour\nfive\nsix\nseven\n";

/// The text of [`FILE`] now: line 2 is changed, and line 5 is added.
pub(crate) const CURRENT: &str = "one\n2\nthree\nfour\nadded\nfive\nsix\nseven\n";

/// The address of the remote where a test needs no other.
const REMOTE: &str = "https://github.com/owner/shop.git";

/// What is on the clipboard before a command copies.
const BEFORE: &str = "copied before";

/// What an agent is told about a file outside its folders (MCPOPTIONS-059).
const OUTSIDE: &str = "The file is outside the folders AI agents may use.";

/// The words that only the closed text of `Vault.cs` has: its last commit, or the file itself in Git's folder.
const SECRET: &str = "treasure-7391";

/// How long a test waits for something that has to happen: longer than the slowest computer needs.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// Switches something off in the application, as the user does.
type SwitchOff = fn(&mut App);

/// How something that an agent started has ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ending {
    /// The status or the result, the kind of the answer when nothing was started, or `refused`.
    pub(crate) status: String,
    /// What was said about it, or an empty text.
    pub(crate) message: String,
}

impl Ending {
    /// Returns whether it did what was asked for.
    pub(crate) fn is_success(&self) -> bool {
        ["finished", "completed", "succeeded"].contains(&self.status.as_str())
    }
}

/// A real workbench with a document of a repository that a person has opened, and an agent that uses it through MCP. The solution is in the folder `app` of the
/// repository, which is the only folder that the agent may use unless it is given another.
pub(crate) struct LineSession {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The workbench. Dropping it would end its services.
    _workbench: Workbench,
    /// The agent's connection.
    client: ChannelAutomationClient,
    /// The folders that the agent was given besides that of the solution.
    folders: Vec<PathBuf>,
    /// The repository.
    pub(crate) repository: TestRepository,
}

impl LineSession {
    /// Opens [`FILE`] with the texts [`COMMITTED`] and [`CURRENT`] in a repository whose remote is at GitHub.
    ///
    /// # Errors
    ///
    /// Returns why something could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        Self::with_file(None, COMMITTED.as_bytes(), CURRENT.as_bytes())
    }

    /// Opens [`FILE`], which was committed with the bytes `committed` and has the bytes `current` now, in a repository with the text `attributes` in
    /// `.gitattributes`.
    ///
    /// # Errors
    ///
    /// Returns why something could not be set up.
    pub(crate) fn with_file(attributes: Option<&str>, committed: &[u8], current: &[u8]) -> Result<Self, String> {
        let set_up = || {
            let repository = TestRepository::new()?;
            if let Some(text) = attributes {
                repository.commit_file(".gitattributes", text)?;
            }
            repository.commit_file("app/Shop.slnx", "<Solution />")?;
            fs::write(repository.path(FILE), committed)?;
            repository.git(["add", "--all"])?;
            repository.git(["commit", "--quiet", "--message", "cart"])?;
            fs::write(repository.path(FILE), current)?;
            repository.git(["remote", "add", "origin", REMOTE])?;
            Ok::<_, io::Error>(repository)
        };
        let session = Self::start(set_up().map_err(|error| error.to_string())?, Vec::new())?;
        session.open(FILE)?;
        session.wait_for_marks();
        Ok(session)
    }

    /// Starts the workbench, opens the solution in `repository` as a person, and connects an agent that was given `folders`. Git writes what it runs to
    /// [`Self::trace`].
    ///
    /// # Errors
    ///
    /// Returns why something could not be set up.
    fn start(repository: TestRepository, folders: Vec<PathBuf>) -> Result<Self, String> {
        let context = TestAppContext::single();
        expect_other_threads(&context);
        let host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (watch, events, _) = FolderWatch::with_reporter();
        let program = || Arc::new(repository.program().with_variable("GIT_TRACE", repository.root().join("trace.txt")));
        let git = GitServiceOptions::new(program()).with_operation_runner(program()).with_folder_watch(watch, events);
        let workbench = context.update(|app| Workbench::create_with_git(app, host, git)).map_err(|error| error.to_string())?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        open_solution_as_a_person(&context, &workbench, &repository.path("app/Shop.slnx")).map_err(|outcome| format!("{outcome:?}"))?;
        let session = Self { context, _workbench: workbench, client, folders, repository };
        session.wait_until("the repository was read", |waiting| waiting.is_idle() && waiting.state("git.repository").get("status") == Some(&json!("ready")));
        Ok(session)
    }

    /// Opens the file `name` of the repository as a person.
    ///
    /// # Errors
    ///
    /// Returns the outcome when it did not open.
    fn open(&self, name: &str) -> Result<(), String> {
        let path = self.repository.path(name).to_string_lossy().into_owned();
        let outcome = self.person_runs("file.open-file", &[("path", &path)]);
        self.wait_until("the document is open", |waiting| waiting.document().pointer("/state/text").is_some_and(Value::is_string));
        if outcome == CommandOutcome::Completed { Ok(()) } else { Err(format!("{outcome:?}")) }
    }

    /// Waits until the marks beside the lines of the document are those of the last commit, which the commands for lines need.
    fn wait_for_marks(&self) {
        self.wait_until("the marks are those of the last commit", |waiting| {
            waiting.document().pointer("/state/changesComparedWith") == Some(&json!("lastCommit")) && waiting.is_idle()
        });
    }

    /// Lets everything that waits happen.
    pub(crate) fn settle(&self) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(Duration::from_secs(1));
        self.context.run_until_parked();
    }

    /// Lets everything go on until `is_met` holds, which depends on Git.
    ///
    /// # Panics
    ///
    /// Panics when that takes too long, which makes the test fail.
    pub(crate) fn wait_until(&self, what: &str, is_met: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + WAIT_LIMIT;
        self.settle();
        while !is_met(self) {
            assert!(Instant::now() < deadline, "not in time: {what}");
            thread::park_timeout(Duration::from_millis(5));
            self.settle();
        }
    }

    /// Returns whether no operation of Git runs and the repository is not being read.
    fn is_idle(&self) -> bool {
        let state = self.state("git.repository");
        state.get("isReading") == Some(&json!(false)) && state.get("runningOperation").is_none_or(Value::is_null)
    }

    /// Waits until no operation of Git runs and the repository is not being read.
    pub(crate) fn wait_idle(&self) {
        self.wait_until("Git has nothing to do", Self::is_idle);
    }

    /// Returns the state `id` as a person sees it.
    pub(crate) fn state(&self, id: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, id)).unwrap_or_default()
    }

    /// Returns the entry of the active document in the state `shell.documents`, as a person sees it.
    fn document(&self) -> Value {
        active_document(&self.state("shell.documents"))
    }

    /// Returns the text of the active document, as a person sees it.
    pub(crate) fn text(&self) -> String {
        self.document().pointer("/state/text").and_then(Value::as_str).unwrap_or_default().to_owned()
    }

    /// Runs the command `id` with the arguments `pairs` as a person does, and lets what it started go on.
    pub(crate) fn person_runs(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.context.update(|app| run(id, pairs, app));
        self.settle();
        outcome
    }

    /// Calls the tool `name` with `arguments` as the agent, and returns its result and whether it is an error.
    pub(crate) fn agent_calls(&self, name: &str, arguments: &Value) -> (Value, bool) {
        let client = json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } });
        let messages = [
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": client }),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            tool_call(2, name, arguments),
        ];
        let responses = mcp_session(&self.context, &self.client, self.folders.clone(), &messages);
        self.settle();
        tool_result(responses.get(1))
    }

    /// Runs the command `id` without arguments as the agent, with its tool.
    pub(crate) fn agent_runs(&self, id: &str) -> (Value, bool) {
        self.agent_calls(&tool_of(id), &json!({}))
    }

    /// Waits until what the agent started with the answer `answer` of a tool is over, and returns how `editor.agent-commands` says that it ended, as the agent
    /// reads it.
    pub(crate) fn end_of(&self, answer: &(Value, bool)) -> Ending {
        let (value, is_error) = answer;
        let text = |name: &str| value.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
        match value.get("operation").and_then(Value::as_u64) {
            Some(number) if !is_error => self.wait_for_end(number, |session| session.agent_calls("state_editor_agent-commands", &json!({})).0),
            // A refusal can be a plain sentence instead of an outcome with a message.
            Some(_) | None if *is_error => Ending { status: "refused".to_owned(), message: value.as_str().map_or_else(|| text("message"), str::to_owned) },
            Some(_) | None => Ending { status: text("kind"), message: text("message") },
        }
    }

    /// Waits until the operation `number` in the state `editor.agent-commands`, which `read` reads, is over, and returns how it ended.
    fn wait_for_end(&self, number: u64, read: impl Fn(&Self) -> Value) -> Ending {
        let entry = |waiting: &Self| {
            let entries = read(waiting).get("operations").and_then(Value::as_array).cloned().unwrap_or_default();
            entries.into_iter().find(|entry| entry.get("operation") == Some(&json!(number))).unwrap_or_default()
        };
        self.wait_until("the command of the agent is over", |waiting| {
            entry(waiting).get("status").and_then(Value::as_str).is_some_and(|status| status != "running")
        });
        let ended = entry(self);
        let text = |name: &str| ended.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
        Ending { status: text("status"), message: text("message") }
    }

    /// Stages the selected lines as the agent, and returns how the operation of Git ended, or how the command did when it started none.
    pub(crate) fn stage(&self) -> Ending {
        let count = self.git_operations().len();
        let ending = self.end_of(&self.agent_runs(STAGE));
        self.end_of_staging(count, ending)
    }

    /// Returns how the operation of Git ended that follows the first `count` ones, or `ending`, how the command ended, when there is none.
    pub(crate) fn end_of_staging(&self, count: usize, ending: Ending) -> Ending {
        self.wait_idle();
        let operations = self.git_operations();
        let text = |operation: &Value, name: &str| operation.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
        operations.get(count..).and_then(<[Value]>::last).map_or(ending, |last| Ending { status: text(last, "result"), message: text(last, "problem") })
    }

    /// Returns the operations of Git, the oldest first.
    pub(crate) fn git_operations(&self) -> Vec<Value> {
        self.state("git.repository").get("operations").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Reverts the selected lines as the agent, and returns how that ended.
    pub(crate) fn revert(&self) -> Ending {
        let ending = self.end_of(&self.agent_runs(REVERT));
        self.finish_revert(ending, |arguments| {
            let given = arguments.map(|(name, value)| (name.to_owned(), json!(value)));
            self.end_of(&self.agent_calls("command_window_answer-question", &Value::Object(Map::from_iter(given))))
        })
    }

    /// Returns how reverting ended, whose command ended with `ending`. When it asks before it reverts, `answer` gives [`REVERT_ANSWER`] with the arguments of
    /// `window.answer-question`, and returns what came of that.
    fn finish_revert(&self, ending: Ending, answer: impl FnOnce([(&'static str, String); 2]) -> Ending) -> Ending {
        match self.question_number() {
            Some(question) => answer([("question", question), ("answer", REVERT_ANSWER.to_owned())]),
            None => ending,
        }
    }

    /// Returns the number of the open question, or `None` without one.
    pub(crate) fn question_number(&self) -> Option<String> {
        self.state("shell.question").get("id").and_then(Value::as_u64).map(|number| number.to_string())
    }

    /// Runs the command `id` as an agent without a connection and does `meanwhile` right after it, before anything that the command left for later goes on.
    /// Returns how the command ended.
    pub(crate) fn agent_runs_while(&self, id: &'static str, meanwhile: impl FnOnce(&mut App)) -> Ending {
        let outcome = self.context.update(|app| {
            let outcome = CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| run(id, &[], agent_app));
            meanwhile(app);
            outcome
        });
        self.end_of_outcome(&outcome)
    }

    /// Reverts the selected lines as [`Self::agent_runs_while`] runs a command, and returns how that ended.
    pub(crate) fn revert_while(&self, meanwhile: impl FnOnce(&mut App)) -> Ending {
        let ending = self.agent_runs_while(REVERT, meanwhile);
        self.finish_revert(ending, |[(question_name, question), (answer_name, answer)]| {
            let pairs = [(question_name, question.as_str()), (answer_name, answer.as_str())];
            let give =
                |app: &mut App| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| run("window.answer-question", &pairs, agent_app));
            let outcome = self.context.update(give);
            self.end_of_outcome(&outcome)
        })
    }

    /// Waits until what `outcome` started is over, and returns how it ended, as a person reads it.
    fn end_of_outcome(&self, outcome: &CommandOutcome) -> Ending {
        self.settle();
        match outcome {
            CommandOutcome::Started { operation } => self.wait_for_end(*operation, |session| session.state("editor.agent-commands")),
            CommandOutcome::Completed => Ending { status: "completed".to_owned(), message: String::new() },
            other @ (CommandOutcome::Asked { .. } | CommandOutcome::NotImplemented { .. } | CommandOutcome::Failed { .. } | CommandOutcome::Unknown) => {
                Ending { status: "refused".to_owned(), message: format!("{other:?}") }
            }
        }
    }

    /// Copies the address of the selected lines as the agent, and returns how that ended and the address, or `None` when nothing was copied.
    pub(crate) fn copy_permalink(&self) -> (Ending, Option<String>) {
        self.context.write_to_clipboard(ClipboardItem::new_string(BEFORE.to_owned()));
        let ending = self.end_of(&self.agent_runs(PERMALINK));
        (ending, self.clipboard().filter(|copied| copied != BEFORE))
    }

    /// Returns the text on the clipboard.
    fn clipboard(&self) -> Option<String> {
        self.context.read_from_clipboard().and_then(|item| item.text())
    }

    /// Puts the caret into `line`, counted from 1, as a person.
    pub(crate) fn go_to(&self, line: &str) {
        self.person_runs("edit.go-to-line", &[("line", line)]);
    }

    /// Switches the permission Discard Unsaved Work on for agents, as the user does.
    pub(crate) fn allow_discarding(&self) {
        self.context.update(|app| switch_agent_permissions_on(app, &[DISCARD_UNSAVED_WORK.name]));
        self.settle();
    }

    /// Returns the name that Git gives the staged bytes of [`FILE`].
    pub(crate) fn staged(&self) -> String {
        self.repository.git(["rev-parse", &format!(":{FILE}")]).unwrap_or_else(|error| error.to_string())
    }

    /// Returns the name that Git gives the bytes `stored`, exactly as they are.
    pub(crate) fn name_of(&self, stored: &[u8]) -> String {
        self.repository.git_in(&self.repository.folder(), ["hash-object", "-w", "--stdin"], stored).unwrap_or_else(|error| error.to_string())
    }

    /// Returns everything that is staged, with names and modes.
    fn index(&self) -> String {
        self.repository.git(["ls-files", "--stage"]).unwrap_or_else(|error| error.to_string())
    }

    /// Returns what the installed Git has been asked to do for Rustide so far.
    pub(crate) fn trace(&self) -> String {
        fs::read_to_string(self.repository.root().join("trace.txt")).unwrap_or_default()
    }
}

/// Runs the command `id` with the arguments `pairs` for whoever `app` works for.
pub(crate) fn run(id: &'static str, pairs: &[(&str, &str)], app: &mut App) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    CommandDispatcher::run(CommandId::new(id), &arguments, app)
}

/// Returns the name of the tool that runs the command `id`.
fn tool_of(id: &str) -> String {
    format!("command_{}", id.replace('.', "_"))
}

/// Returns the entry of the active document in `documents`, the state `shell.documents`, or null.
fn active_document(documents: &Value) -> Value {
    let all = documents["documents"].as_array().cloned().unwrap_or_default();
    all.into_iter().find(|document| document["isActive"] == json!(true)).unwrap_or_default()
}

/// Opens `Vault.cs` in the place `name` of a repository, for an agent that was given the repository's folder itself when `is_given_repository` is set. The file
/// lies outside the solution's folder at `out`, behind the link `app/link` that leads out of the repository, and in Git's folder. Where Git knows it, the last
/// commit has [`SECRET`] in a line that is changed now; in Git's folder the file has it.
///
/// # Errors
///
/// Returns why something could not be set up.
fn closed_session(name: &str, is_given_repository: bool) -> Result<LineSession, String> {
    let committed = format!("one\n{SECRET}\nthree\n");
    let set_up = || {
        let repository = TestRepository::new()?;
        repository.commit_file("app/Shop.slnx", "<Solution />")?;
        repository.commit_file("out/Vault.cs", &committed)?;
        repository.commit_file("app/link/Vault.cs", &committed)?;
        repository.write("out/Vault.cs", "one\nchanged\nthree\n")?;
        repository.write(".git/Vault.cs", &committed)?;
        let elsewhere = repository.root().join("elsewhere");
        fs::create_dir_all(&elsewhere)?;
        fs::write(elsewhere.join("Vault.cs"), "one\nchanged\nthree\n")?;
        fs::remove_dir_all(repository.path("app/link"))?;
        link_folder(&elsewhere, &repository.path("app/link"))?;
        repository.git(["remote", "add", "origin", REMOTE])?;
        Ok::<_, io::Error>(repository)
    };
    let repository = set_up().map_err(|error| error.to_string())?;
    let folders = if is_given_repository { vec![repository.folder()] } else { Vec::new() };
    let session = LineSession::start(repository, folders)?;
    session.open(name)?;
    session.wait_idle();
    session.person_runs("edit.select-all", &[]);
    session.allow_discarding();
    Ok(session)
}

/// Runs the three commands as the agent on the closed file `name`, which [`closed_session`] has opened in `session`, checks that none changes anything or tells
/// the agent a word of the text that is closed to it, and returns how each of them ended.
fn check_closed_file(session: &LineSession, name: &str) -> [Ending; 3] {
    let contents = || (session.index(), session.text(), fs::read_to_string(session.repository.path(name)).unwrap_or_default());
    let before = contents();

    let answers = [STAGE, REVERT, PERMALINK].map(|command| {
        session.context.write_to_clipboard(ClipboardItem::new_string(BEFORE.to_owned()));
        let answer = session.agent_runs(command);
        let ending = session.end_of(&answer);
        session.wait_idle();
        assert_eq!(contents(), before, "{name}, {command}: {ending:?}");
        assert_eq!(session.clipboard().as_deref(), Some(BEFORE), "{name}, {command}: {ending:?}");
        assert_eq!(session.question_number(), None, "{name}, {command}: a question opened: {ending:?}");
        assert!(!answer.0.to_string().contains(SECRET), "{name}, {command}: {answer:?}");
        ending
    });
    for state in ["shell_documents", "shell_status-bar", "editor_agent-commands", "git_repository", "comparison_active"] {
        let (told, is_error) = session.agent_calls(&format!("state_{state}"), &json!({}));
        assert!(!is_error, "{name}: the agent can read {state}");
        assert!(!told.to_string().contains(SECRET), "{name}: {state} tells the text: {told}");
    }
    assert!(answers.iter().all(|ending| !ending.is_success()), "{name}: {answers:?}");
    answers
}

/// Covers GITLINK-046, GITBASE-082 and AGENTS.md rule 62: an agent stages the line of the caret of a file in its folder without any permission, reads under the
/// number of the operation that the command is over, and then that Git's operation succeeded.
#[test]
fn stage_selected_range_when_an_agent_may_use_the_file_should_stage_the_line_and_tell_the_end() {
    // Arrange
    let session = LineSession::new().expect("the file opens");
    session.agent_calls("command_edit_go-to-line", &json!({ "line": "2" }));

    // Act
    let answer = session.agent_runs(STAGE);
    let ending = session.end_of(&answer);
    session.wait_idle();

    // Assert
    let operations = session.agent_calls("state_git_repository", &json!({})).0["operations"].clone();
    assert_eq!((answer.1, &answer.0["kind"]), (false, &json!("started")), "{answer:?}");
    assert_eq!(ending, Ending { status: "finished".to_owned(), message: String::new() });
    assert_eq!(operations.as_array().map(Vec::len), Some(1), "{operations}");
    assert_eq!(operations[0]["result"], json!("succeeded"), "{operations}");
    assert_eq!(session.staged(), session.name_of(COMMITTED.replace("two", "2").as_bytes()), "only the line of the caret is staged");
    assert_eq!(session.text(), CURRENT, "the document stays");
}

/// Covers GITLINK-046 and AGENTS.md rule 62: with Discard Unsaved Work an agent reverts the line of the caret in the document, reads that it is over, and
/// nothing is written or staged.
#[test]
fn revert_selected_range_when_an_agent_has_the_permission_should_revert_the_line_and_tell_the_end() {
    // Arrange
    let session = LineSession::new().expect("the file opens");
    session.allow_discarding();
    session.agent_calls("command_edit_go-to-line", &json!({ "line": "2" }));
    let staged = session.staged();

    // Act
    let ending = session.revert();

    // Assert
    assert!(ending.is_success(), "{ending:?}");
    assert_eq!(session.text(), CURRENT.replace("2\n", "two\n"));
    assert_eq!(fs::read_to_string(session.repository.path(FILE)).ok().as_deref(), Some(CURRENT), "nothing is written");
    assert_eq!(session.staged(), staged, "nothing is staged");
}

/// Covers GITLINK-047 and AGENTS.md rule 62: an agent copies the address of the line of the caret without any permission, and reads that it is over.
#[test]
fn copy_permalink_when_an_agent_may_use_the_file_should_copy_the_address_and_tell_the_end() {
    // Arrange
    let session = LineSession::new().expect("the file opens");
    session.agent_calls("command_edit_go-to-line", &json!({ "line": "6" }));

    // Act
    let (ending, copied) = session.copy_permalink();

    // Assert
    let commit = session.repository.git(["rev-parse", "HEAD"]).expect("there is a commit");
    assert_eq!(ending, Ending { status: "finished".to_owned(), message: String::new() });
    // One line was added above it, so it is line 5 of the commit.
    assert_eq!(copied, Some(format!("https://github.com/owner/shop/blob/{commit}/app/Cart.cs#L5")));
}

/// Covers GITLINK-046, GITLINK-047, COMPARE-105 and MCPOPTIONS-059: a person has opened a changed file outside the folders of the agent. The agent is refused
/// all three commands with the sentence of a file outside, and the person can still use them.
#[test]
fn range_commands_when_the_file_is_outside_the_folders_of_the_agent_should_change_and_tell_nothing() {
    // Arrange
    let session = closed_session("out/Vault.cs", false).expect("the closed file opens");

    // Act
    let endings = check_closed_file(&session, "out/Vault.cs");

    // Assert
    assert!(endings.iter().all(|ending| ending.message.contains(OUTSIDE)), "{endings:?}");
    let before = session.index();
    session.wait_for_marks();
    let outcome = session.person_runs(STAGE, &[]);
    session.wait_until("the person has staged the lines", |waiting| waiting.is_idle() && waiting.index() != before);
    assert!(!matches!(outcome, CommandOutcome::NotImplemented { .. }), "{outcome:?}");
}

/// Covers GITLINK-046, GITLINK-047, COMPARE-105 and MCPOPTIONS-059: the name of the file lies in the folder of the agent, but a link leads out of it.
#[test]
fn range_commands_when_a_link_leads_the_file_outside_should_change_and_tell_nothing() {
    // Arrange
    let session = closed_session("app/link/Vault.cs", false).expect("the closed file opens");

    // Act
    let endings = check_closed_file(&session, "app/link/Vault.cs");

    // Assert
    assert!(endings.iter().all(|ending| !ending.message.is_empty()), "each says why: {endings:?}");
}

/// Covers GITLINK-046, GITLINK-047, GITBASE-098 and MCPOPTIONS-054: the agent may use the whole folder of the repository, but not what lies in `.git`.
#[test]
fn range_commands_when_the_file_is_in_gits_folder_should_change_and_tell_nothing() {
    // Arrange
    let session = closed_session(".git/Vault.cs", true).expect("the closed file opens");

    // Act
    let endings = check_closed_file(&session, ".git/Vault.cs");

    // Assert
    assert!(endings.iter().all(|ending| !ending.message.is_empty()), "each says why: {endings:?}");
}

/// Covers GITLINK-046, MCPOPTIONS-043 and ADR 0006: without Discard Unsaved Work the agent is told which permission is missing. Nothing is reverted, started or
/// asked.
#[test]
fn revert_selected_range_when_the_permission_is_off_should_refuse_and_name_it() {
    // Arrange
    let session = LineSession::new().expect("the file opens");
    session.go_to("2");

    // Act
    let answer = session.agent_runs(REVERT);

    // Assert
    assert!(is_refused(Some(&answer), DISCARD_UNSAVED_WORK.name), "{answer:?}");
    assert_eq!(session.text(), CURRENT);
    assert_eq!(session.question_number(), None, "nothing is asked");
    assert_eq!(session.agent_calls("state_editor_agent-commands", &json!({})).0["operations"], json!([]), "nothing was started");
}

/// Covers GITLINK-046, MCPOPTIONS-041 and MCPOPTIONS-043: what the user switches off while the version of the commit is read holds for the revert that waits
/// for it. Without that it goes on, so the first case shows that the others fail for this reason only.
#[test]
fn revert_selected_range_when_something_is_switched_off_while_it_waits_should_revert_nothing_and_say_why() {
    let cases: [(&str, SwitchOff, Option<&str>); 3] = [
        ("nothing", |_| {}, None),
        (
            "the permission",
            |app| switch_agent_permissions_off(app, &[DISCARD_UNSAVED_WORK.name]),
            Some("needs the permission Discard Unsaved Work, which is off for AI agents"),
        ),
        ("MCP", |app| switch_mcp(app, false), Some("MCP was switched off meanwhile")),
    ];
    for (case, switch_off, expected) in cases {
        // Arrange
        let session = LineSession::new().expect("the file opens");
        session.allow_discarding();
        session.go_to("2");

        // Act
        let ending = session.revert_while(switch_off);

        // Assert
        assert_eq!(session.text() == CURRENT, expected.is_some(), "switched off: {case}, {ending:?}");
        assert_eq!(ending.is_success(), expected.is_none(), "switched off: {case}, {ending:?}");
        assert!(ending.message.contains(expected.unwrap_or_default()), "switched off: {case}, {ending:?}");
    }
}

/// Covers NOTDONE-007, GITLINK-025 and BREAKPOINT-106: in a text file outside of every repository an agent reads the submenus Git and Breakpoint as dimmed and
/// built, without rows, and a submenu in which nothing is built yet as not implemented. For a file of the repository Git has rows and is not dimmed.
#[test]
fn context_menu_when_an_agent_reads_submenus_without_rows_should_tell_dimmed_ones_from_ones_that_nobody_built() {
    // Arrange
    let session = LineSession::new().expect("the file opens");
    let row_of = |label: &str| {
        let rows = active_document(&session.agent_calls("state_shell_documents", &json!({})).0)["state"]["contextMenu"].as_array().cloned();
        rows.unwrap_or_default().into_iter().find(|row| row["kind"] == json!("submenu") && row["label"] == json!(label)).unwrap_or_default()
    };
    let in_repository = row_of("Git");
    let loose = session.repository.root().join("Loose.txt");
    fs::write(&loose, "text\n").expect("the file can be written");

    // Act
    let opened = session.person_runs("file.open-file", &[("path", &loose.to_string_lossy())]);

    // Assert
    session.wait_until("the document is open", |waiting| waiting.text() == "text\n");
    assert_eq!(opened, CommandOutcome::Completed);
    assert!(in_repository["rows"].as_array().is_some_and(|rows| !rows.is_empty()) && in_repository.get("isEnabled").is_none(), "{in_repository}");
    for label in ["Git", "Breakpoint"] {
        let row = row_of(label);
        assert_eq!((&row["isEnabled"], &row["isImplemented"], &row["rows"]), (&json!(false), &json!(true), &json!([])), "{label}: {row}");
    }
    assert_eq!(row_of("Snippet")["isImplemented"], json!(false), "{}", row_of("Snippet"));
}
