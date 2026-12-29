//! The behavior tests of AGENTS.md rule 62 for Git: an agent reads the state of the solution's repository, stages, unstages and writes the commit message
//! through MCP alone, against a real workbench and the installed Git. Committing needs a permission (GITBASE-087).

use std::{
    fs, io,
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_git::{GitServiceOptions, fixtures::TestRepository};
use rustide_platform::FolderWatch;
use rustide_user_interface::{CommandDispatcher, StateRegistry, fixtures::with_mcp_on};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::{
    dangerous_actions_over_mcp::is_refused,
    workbench_over_mcp::{mcp_session, open_solution_as_a_person, tool_call, tool_result},
};

/// A real workbench that an agent uses through MCP, with a solution in a folder of a repository. The agent may use the solution's folder only.
struct AgentSession {
    /// The application.
    context: TestAppContext,
    /// The workbench, for what the person does in it.
    workbench: Workbench,
    /// The agent's connection.
    client: ChannelAutomationClient,
    /// The repository. New in it are `app/a.txt`, `app/b.txt` and `outside.txt`; the solution is in `app`.
    repository: TestRepository,
}

impl AgentSession {
    /// Creates the repository, starts the workbench, opens the solution as a person and waits until the repository was read.
    ///
    /// # Errors
    ///
    /// Returns why something could not be set up.
    fn new() -> io::Result<Self> {
        let repository = TestRepository::new()?;
        repository.commit_file("app/Shop.slnx", "<Solution />")?;
        for name in ["app/a.txt", "app/b.txt", "outside.txt"] {
            repository.write(name, "new")?;
        }
        let context = TestAppContext::single();
        let host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (watch, events, _) = FolderWatch::with_reporter();
        let git = GitServiceOptions::new(Arc::new(repository.program())).with_operation_runner(Arc::new(repository.program())).with_folder_watch(watch, events);
        let workbench = context.update(|app| Workbench::create_with_git(app, host, git)).map_err(io::Error::other)?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        open_solution_as_a_person(&context, &workbench, &repository.path("app/Shop.slnx")).map_err(|outcome| io::Error::other(format!("{outcome:?}")))?;
        let session = Self { context, workbench, client, repository };
        session.wait_until(|_| true);
        Ok(session)
    }

    /// Calls the tools `calls`, each with its arguments, one after the other in one MCP session, and returns each result and whether it is an error.
    fn call(&self, calls: &[(&str, Value)]) -> Vec<(Value, bool)> {
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
        let mut messages = vec![initialize, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })];
        messages.extend((2..).zip(calls).map(|(id, (name, arguments))| tool_call(id, name, arguments)));
        let responses = mcp_session(&self.context, &self.client, vec![self.repository.path("app")], &messages);
        self.context.run_until_parked();
        responses.iter().skip(1).map(|response| tool_result(Some(response))).collect()
    }

    /// Waits, for as long as Git takes, until no operation and no read runs and the state `git.repository` is as `is_expected` wants it.
    fn wait_until(&self, is_expected: impl Fn(&Value) -> bool) {
        let (signal, notified) = async_channel::unbounded();
        let _subscription = self.context.update(|app| {
            app.observe(&self.workbench.git, move |_, _| {
                let _is_sent = signal.try_send(()).is_ok();
            })
        });
        self.context.executor().allow_parking();
        loop {
            let state = self.context.read(|app| StateRegistry::read(app, "git.repository")).unwrap_or_default();
            if state.get("isReading") == Some(&json!(false)) && state.get("runningOperation").is_none_or(Value::is_null) && is_expected(&state) {
                break;
            }
            let _is_notified = self.context.foreground_executor().block_test(notified.recv()).is_ok();
        }
    }

    /// Returns the names of the files that the next commit would change, as Git lists them.
    ///
    /// # Errors
    ///
    /// Returns what Git said when it fails.
    fn staged_files(&self) -> io::Result<String> {
        self.repository.git(["diff", "--cached", "--name-only"])
    }
}

/// Covers GITBASE-014, GITBASE-080, GITBASE-081, GITCHANGES-092 and LONGSTATE-040. Reading needs no permission.
#[test]
fn serve_mcp_when_an_agent_reads_the_repository_should_return_its_state_and_its_files_in_parts() {
    // Arrange
    let session = AgentSession::new().expect("git works");

    // Act
    let first = session.call(&[("state_git_repository", json!({})), ("state_git_changed-files", json!({ "start": 1, "count": 1 }))]);
    session.repository.git(["checkout", "--quiet", "-b", "topic"]).expect("git works");
    let refreshing = session.call(&[("command_git_refresh", json!({}))]);
    session.wait_until(|_| true);
    let second = session.call(&[("state_git_repository", json!({}))]);

    // Assert
    let [(repository_state, false), (files_state, false)] = &first[..] else { panic!("both states can be read: {first:?}") };
    assert_eq!(
        ["/status", "/name", "/branch"].map(|pointer| repository_state.pointer(pointer)),
        [Some(&json!("ready")), Some(&json!("Shop")), Some(&json!("main"))]
    );
    assert_eq!(files_state.pointer("/files/0/path"), Some(&json!("app/b.txt")), "state: {files_state}");
    assert_eq!(files_state.pointer("/files/1"), None, "state: {files_state}");
    assert_eq!(files_state.pointer("/fileCount"), Some(&json!(3)), "state: {files_state}");
    assert_eq!(refreshing.first().map(|(_, is_error)| *is_error), Some(false), "response: {refreshing:?}");
    assert_eq!(second.first().and_then(|(state, _)| state.pointer("/branch")), Some(&json!("topic")));
}

/// Covers MERGEEDITOR-080, MERGEEDITOR-081, MERGEEDITOR-082 and AGENTS.md rule 62: an agent merges a file in conflict from opening it to accepting.
#[test]
fn serve_mcp_when_an_agent_merges_a_file_should_decide_and_accept() {
    // Arrange
    let session = AgentSession::new().expect("git works");
    let repository = &session.repository;
    repository.commit_file("app/clash.txt", "one\ntwo\nthree\n").expect("git works");
    repository.git(["checkout", "--quiet", "-b", "topic"]).expect("git works");
    repository.commit_file("app/clash.txt", "one\nTWO topic\nthree\n").expect("git works");
    repository.git(["checkout", "--quiet", "main"]).expect("git works");
    repository.commit_file("app/clash.txt", "one\nTWO main\nthree\n").expect("git works");
    let merged = repository.git(["merge", "--quiet", "topic"]);
    session.call(&[("command_git_refresh", json!({}))]);
    session.wait_until(|state| state.pointer("/fileCounts/unmerged") == Some(&json!(1)));
    let file = json!({ "path": repository.path("app/clash.txt").to_string_lossy() });
    let read_merge = || session.call(&[("state_git_merge-editor", json!({}))]).into_iter().next().map(|(state, _)| state).unwrap_or_default();

    // Act
    let opening = session.call(&[("command_git_merge-file", file)]);
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut opened = read_merge();
    while opened["blockCount"] != json!(1) && Instant::now() < deadline {
        thread::yield_now();
        opened = read_merge();
    }
    let deciding = session.call(&[
        ("command_git_merge-take-incoming", json!({ "block": "1" })),
        ("command_git_merge-vertical-view", json!({})),
        ("state_git_merge-editor", json!({})),
        ("command_git_accept-merge", json!({})),
    ]);
    session.wait_until(|state| state.pointer("/fileCounts/unmerged") == Some(&json!(0)));

    // Assert
    assert!(merged.is_err(), "the merge stops at the conflict");
    assert_eq!(opening.first().map(|(_, is_error)| *is_error), Some(false), "{opening:?}");
    assert_eq!((&opened["openCount"], &opened["layout"]), (&json!(1), &json!("mixed")), "{opened}");
    assert!(deciding.iter().all(|(_, is_error)| !is_error), "{deciding:?}");
    let decided = &deciding[2].0;
    assert_eq!((&decided["openCount"], &decided["layout"]), (&json!(0), &json!("vertical")), "{decided}");
    assert_eq!(decided["blocks"][0]["taken"], json!(["incoming"]), "{decided}");
    assert_eq!(fs::read_to_string(repository.path("app/clash.txt")).ok().as_deref(), Some("one\nTWO topic\nthree\n"));
    assert_eq!(session.staged_files().ok().as_deref().map(str::trim), Some("app/clash.txt"));
}

/// Covers GITBAR-021 and AGENTS.md rule 62: an agent reads what a person sees at the right end of the status bar.
#[test]
fn serve_mcp_when_an_agent_reads_the_status_bar_should_return_what_it_shows_of_git() {
    // Arrange
    let session = AgentSession::new().expect("git works");

    // Act
    let results = session.call(&[("state_shell_status-bar", json!({}))]);

    // Assert
    let [(status_bar, false)] = &results[..] else { panic!("the state can be read: {results:?}") };
    let items = status_bar.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    let shown: Vec<[&str; 2]> = items.iter().map(|item| ["id", "text"].map(|field| item.get(field).and_then(Value::as_str).unwrap_or_default())).collect();
    let expected = [["git.changed-files", "3"], ["git.branch", "main"], ["git.repository", "Shop"]];
    assert_eq!(shown, expected, "without a server there are no commits to exchange: {status_bar}");
}

/// Covers GITCHANGES-090, GITCHANGES-091, GITBASE-085 and LONGSTATE-040: an agent works in the Git Changes window as a person does, and needs no permission for
/// it. Files outside of its folders it only sees.
#[test]
fn serve_mcp_when_an_agent_uses_the_changes_window_should_select_collapse_and_open() {
    // Arrange
    let session = AgentSession::new().expect("git works");
    let on = |name: &str| json!({ "section": "changes", "path": session.repository.path(name).to_string_lossy() });
    let names = |state: &Value| -> Vec<String> {
        let rows = state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        rows.iter().skip(1).filter_map(|row| row.get("name")?.as_str().map(str::to_owned)).collect()
    };

    // Act
    let shown = session.call(&[("command_view_git-changes", json!({})), ("state_git_changes", json!({}))]);
    let selecting = session.call(&[
        ("command_git_toggle-changes-node", on("app")),
        ("state_git_changes", json!({})),
        ("command_git_toggle-changes-node", on("app")),
        ("command_git_select-change", on("app/b.txt")),
        ("state_git_changes", json!({ "start": 3, "count": 1 })),
    ]);
    let opening = session.call(&[
        ("command_git_open-changed-file", json!({ "path": session.repository.path("app/b.txt").to_string_lossy() })),
        ("state_shell_documents", json!({})),
        ("command_git_open-changed-file", json!({ "path": session.repository.path("outside.txt").to_string_lossy() })),
        ("command_git_set-commit-message", json!({ "text": "one\ntwo" })),
        ("state_git_changes", json!({ "count": 0 })),
    ]);

    // Assert
    let errors = |results: &[(Value, bool)]| results.iter().map(|(_, is_error)| *is_error).collect::<Vec<_>>();
    assert_eq!(errors(&shown), [false, false], "{shown:?}");
    assert_eq!(shown.get(1).map(|(state, _)| names(state)), Some(["app", "a.txt", "b.txt", "outside.txt"].map(str::to_owned).to_vec()));
    assert_eq!(errors(&selecting), [false; 5], "{selecting:?}");
    assert_eq!(selecting.get(1).map(|(state, _)| names(state)), Some(["app", "outside.txt"].map(str::to_owned).to_vec()));
    let row = selecting.get(4).and_then(|(state, _)| state.pointer("/rows/0")).cloned().unwrap_or_default();
    assert_eq!((row.get("name"), row.get("isSelected")), (Some(&json!("b.txt")), Some(&json!(true))), "{row}");
    assert_eq!(errors(&opening), [false, false, true, false, false], "{opening:?}");
    assert!(opening.get(1).is_some_and(|(state, _)| state.to_string().contains("b.txt")), "{opening:?}");
    let state = opening.get(4).map_or_default(|(state, _)| state.clone());
    assert_eq!((state.get("message"), state.get("rowCount"), state.get("rows")), (Some(&json!("one\ntwo")), Some(&json!(5)), Some(&json!([]))));
}

/// Covers GITBASE-080, GITBASE-082, GITBASE-085, GITCHANGES-060 and GITCHANGES-061: staging needs no permission, but stays in the folders the agent may use.
#[test]
fn serve_mcp_when_an_agent_stages_should_change_only_what_it_may_name() {
    // Arrange
    let session = AgentSession::new().expect("git works");
    let path = |name: &str| json!({ "path": session.repository.path(name).to_string_lossy() });

    // Act
    let refused =
        session.call(&[("command_git_stage", path("outside.txt")), ("command_git_stage", json!({ "path": session.repository.folder().to_string_lossy() }))]);
    let after_refusing = session.staged_files().expect("git works");
    let staging = session.call(&[("command_git_stage", path("app/a.txt"))]);
    session.wait_until(|state| state.pointer("/operations/0/result") != Some(&json!("running")));
    let after_staging = session.staged_files().expect("git works");
    let state = session.call(&[("state_git_repository", json!({}))]);
    let staging_all = session.call(&[("command_git_stage-all", json!({}))]);
    session.wait_until(|_| true);
    let after_staging_all = session.staged_files().expect("git works");
    session.call(&[("command_git_unstage-all", json!({}))]);
    session.wait_until(|_| true);

    // Assert
    assert!(refused.iter().all(|(_, is_error)| *is_error), "{refused:?}");
    assert_eq!(after_refusing, "");
    assert_eq!(staging.first().and_then(|(outcome, _)| outcome.get("kind")), Some(&json!("started")), "{staging:?}");
    assert_eq!(after_staging, "app/a.txt");
    let operation = state.first().and_then(|(repository_state, _)| repository_state.pointer("/operations/0")).cloned().unwrap_or_default();
    assert_eq!(operation.get("number"), staging.first().and_then(|(outcome, _)| outcome.get("operation")), "{operation}");
    assert_eq!((operation.get("kind"), operation.get("result")), (Some(&json!("stage")), Some(&json!("succeeded"))), "{operation}");
    assert_eq!(staging_all.first().map(|(_, is_error)| *is_error), Some(false), "the whole repository may be staged: {staging_all:?}");
    assert_eq!(after_staging_all, "app/a.txt\napp/b.txt\noutside.txt");
    assert_eq!(session.staged_files().ok().as_deref(), Some(""));
}

/// Covers GITBASE-085, "A command that is left to take its path from the selected row names that row's path", MCPOPTIONS-059 and AGENTS.md rule 63: the
/// person selects the changed file outside the solution's folder, and the agent's Stage without a path is refused with the sentence for files outside and
/// stages nothing. For the selected file in the solution's folder it stages that file.
#[test]
fn serve_mcp_when_an_agent_stages_the_selected_row_should_refuse_the_file_outside_its_folders() {
    // Arrange
    let session = AgentSession::new().expect("git works");
    let run_as_the_person = |id: &'static str, arguments: &CommandArguments| {
        let outcome = session.context.update(|app| CommandDispatcher::run(CommandId::new(id), arguments, app));
        session.context.run_until_parked();
        outcome
    };
    let row = |name: &str| CommandArguments::default().with("section", "changes").with("path", session.repository.path(name).to_string_lossy());
    let shown = run_as_the_person("view.git-changes", &CommandArguments::default());

    // Act
    let selected_outside = run_as_the_person("git.select-change", &row("outside.txt"));
    let refused = session.call(&[("command_git_stage", json!({}))]);
    session.wait_until(|_| true);
    let after_refusing = session.staged_files().expect("git works");
    let selected_inside = run_as_the_person("git.select-change", &row("app/a.txt"));
    let staging = session.call(&[("command_git_stage", json!({}))]);
    session.wait_until(|_| true);
    let after_staging = session.staged_files().expect("git works");

    // Assert
    assert_eq!((shown, selected_outside, selected_inside), (CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed));
    let (answer, is_error) = refused.first().cloned().unwrap_or_default();
    let message = answer.get("message").and_then(Value::as_str).unwrap_or_default();
    assert!(is_error && message.contains("The file is outside the folders AI agents may use."), "{refused:?}");
    assert_eq!(after_refusing, "", "the file outside the agent's folders was staged");
    assert_eq!(staging.first().and_then(|(outcome, _)| outcome.get("kind")), Some(&json!("started")), "{staging:?}");
    assert_eq!(after_staging, "app/a.txt");
}

/// Covers GITBASE-032, GITBASE-087, GITBASE-096 and ADR 0006: an agent writes the message, and the person commits. What is refused changes nothing and asks
/// nothing.
#[test]
fn serve_mcp_when_an_agent_commits_should_refuse_and_name_the_permission() {
    // Arrange
    let session = AgentSession::new().expect("git works");
    let file = session.repository.path("app/a.txt").to_string_lossy().into_owned();
    let edited = session.call(&[
        ("command_git_set-commit-message", json!({ "text": "from an agent" })),
        ("command_file_open-file", json!({ "path": file })),
        ("command_editor_set-selection", json!({ "anchor": "0" })),
        ("command_editor_insert-text", json!({ "text": "changed " })),
    ]);
    let before = session.repository.git(["rev-parse", "HEAD"]).expect("git works");
    let configuration = fs::read_to_string(session.repository.user_configuration()).expect("the file is there");

    // Act
    let refused = session.call(&[
        ("command_git_commit-all", json!({})),
        ("command_git_commit-staged", json!({})),
        ("command_git_cancel-operation", json!({})),
        ("command_git_set-identity", json!({ "name": "An Agent", "email": "agent@example.invalid" })),
    ]);

    // Assert
    let states = session.call(&[("state_shell_question", json!({})), ("state_git_repository", json!({}))]);
    let message = session.context.read(|app| session.workbench.git.read(app).commit_message().to_owned());
    assert!(edited.iter().all(|(_, is_error)| !is_error), "{edited:?}");
    assert_eq!(refused.len(), 4);
    assert!(refused.iter().all(|result| is_refused(Some(result), "Commit")), "{refused:?}");
    assert_eq!(states.first().and_then(|(question, _)| question.get("id")), Some(&Value::Null), "nothing was asked");
    assert_eq!(states.get(1).and_then(|(state, _)| state.get("operations")), Some(&json!([])));
    assert_eq!(session.repository.git(["rev-parse", "HEAD"]).ok(), Some(before));
    assert_eq!(fs::read_to_string(session.repository.user_configuration()).ok(), Some(configuration));
    assert_eq!(message, "from an agent");
}

/// Covers GITBASE-043, GITBASE-080, GITBASE-096 and AGENTS.md rule 62: an agent opens the identity dialog, fills it and reads it, and cannot save it without
/// the permission Commit. The person then presses Save and Commit, and Git's configuration is written and the commit made.
#[test]
fn serve_mcp_when_an_agent_fills_the_identity_dialog_should_wait_for_the_person_to_confirm() {
    // Arrange
    let session = AgentSession::new().expect("git works");
    let before = session.repository.git(["rev-parse", "HEAD"]).ok();
    let message = session.call(&[("command_git_set-commit-message", json!({ "text": "from the dialog" }))]);

    // Act
    let filled = session.call(&[
        ("state_git_identity", json!({})),
        ("command_git_open-identity-dialog", json!({})),
        ("command_git_set-identity-name", json!({ "name": "Grace Example" })),
        ("command_git_set-identity-email", json!({ "email": "grace@example.invalid" })),
        ("command_git_set-identity-scope", json!({ "scope": "repository" })),
        ("state_git_identity", json!({})),
        ("command_git_confirm-identity", json!({})),
        ("state_git_identity", json!({})),
    ]);
    let refused = (session.repository.git(["config", "--local", "--get", "user.name"]).ok(), session.repository.git(["rev-parse", "HEAD"]).ok());
    let confirmed = session.context.update(|app| CommandDispatcher::run(CommandId::new("git.confirm-identity"), &CommandArguments::default(), app));
    session.wait_until(|state| state.pointer("/operations/1/result") == Some(&json!("succeeded")));
    let after = session.call(&[("state_git_identity", json!({})), ("state_git_repository", json!({}))]);

    // Assert
    let expected = json!({ "name": "Grace Example", "email": "grace@example.invalid", "scope": "repository", "isSaveEnabled": true });
    assert_eq!(message.first().map(|(_, is_error)| *is_error), Some(false), "{message:?}");
    assert!(filled.iter().take(6).all(|(_, is_error)| !is_error), "{filled:?}");
    assert!(is_refused(filled.get(6), "Commit"), "{filled:?}");
    assert_eq!(filled.first().map(|(state, _)| state), Some(&Value::Null), "the dialog is closed at first");
    assert_eq!(filled.get(5).map(|(state, _)| state), Some(&expected));
    assert_eq!(filled.get(7).map(|(state, _)| state), Some(&expected), "the dialog stays open");
    assert!(matches!(confirmed, CommandOutcome::Started { operation: 1 }), "{confirmed:?}");
    assert_eq!(refused, (None, before.clone()), "nothing was written for the agent");
    assert_eq!(session.repository.git(["config", "--local", "--get", "user.name"]).ok().as_deref(), Some("Grace Example"));
    assert_eq!(session.repository.git(["log", "--format=%an <%ae>", "-1"]).ok().as_deref(), Some("Grace Example <grace@example.invalid>"));
    assert_ne!(session.repository.git(["rev-parse", "HEAD"]).ok(), before);
    assert_eq!(after.first().map(|(state, _)| state), Some(&Value::Null), "the dialog closed when it was saved");
    assert_eq!(after.get(1).and_then(|(state, _)| state.pointer("/operations/1/kind")), Some(&json!("commit")));
    assert_eq!(after.get(1).and_then(|(state, _)| state.pointer("/operations/1/result")), Some(&json!("succeeded")));
}

/// Covers GITBASE-050, GITBASE-084 and QUESTION-064 for agents: they get the same question as a person, and since staging needs no permission, neither does
/// saving first. Where the path leads is looked up before anything is asked (GITBASE-085), so the command has started, and its question shows in the state.
#[test]
fn serve_mcp_when_an_agent_stages_a_file_with_unsaved_changes_should_let_it_save_them() {
    // Arrange
    let session = AgentSession::new().expect("git works");
    let file = session.repository.path("app/a.txt").to_string_lossy().into_owned();
    session.call(&[
        ("command_file_open-file", json!({ "path": file })),
        ("command_editor_set-selection", json!({ "anchor": "0" })),
        ("command_editor_insert-text", json!({ "text": "changed " })),
    ]);

    // Act
    let started = session.call(&[("command_git_stage", json!({ "path": file }))]);
    session.wait_until(|state| state.pointer("/operations/0/result") == Some(&json!("asked")));
    let asked = session.call(&[("state_shell_question", json!({}))]);
    let after_asking = session.staged_files().expect("git works");
    let question = asked.first().and_then(|(prompt, _)| prompt.get("id")).and_then(Value::as_u64).map_or_else(String::new, |number| number.to_string());
    let answered = session.call(&[("command_window_answer-question", json!({ "question": question, "answer": "save" }))]);
    assert_eq!(answered.first().map(|(_, is_error)| *is_error), Some(false), "nothing will start: {asked:?} {answered:?}");
    session.wait_until(|state| state.pointer("/operations/1/result").is_some_and(|result| result != "running"));

    // Assert
    assert_eq!(started.first().and_then(|(outcome, _)| outcome.get("kind")), Some(&json!("started")), "{started:?}");
    assert_eq!(asked.first().and_then(|(prompt, _)| prompt.pointer("/items/0/path")), Some(&json!(file)), "{asked:?}");
    assert_eq!(after_asking, "");
    assert_eq!(session.repository.git(["show", ":app/a.txt"]).ok().as_deref(), Some("changed new"));
}

/// Covers GITBASE-084, GITBASE-087 and QUESTION-062: the person commits, and is asked about unsaved changes. An answer that goes on would commit, so an agent
/// cannot give it without the permission Commit. The question stays open for the person; the way out is open to the agent.
#[test]
fn serve_mcp_when_an_agent_answers_the_question_of_a_persons_commit_should_not_commit() {
    // Arrange
    let session = AgentSession::new().expect("git works");
    let file = session.repository.path("app/a.txt").to_string_lossy().into_owned();
    session.call(&[
        ("command_git_set-commit-message", json!({ "text": "from a person" })),
        ("command_file_open-file", json!({ "path": file })),
        ("command_editor_insert-text", json!({ "text": "changed " })),
    ]);
    let before = session.repository.git(["rev-parse", "HEAD"]).expect("git works");
    let asked = session.context.update(|app| CommandDispatcher::run(CommandId::new("git.commit-all"), &CommandArguments::default(), app));
    let CommandOutcome::Asked { question } = asked else { panic!("the person is asked first: {asked:?}") };
    let answer = |given: &str| ("command_window_answer-question", json!({ "question": question.to_string(), "answer": given }));

    // Act
    let refused = session.call(&[answer("save"), answer("dont-save"), ("state_shell_question", json!({}))]);
    let canceled = session.call(&[answer("cancel"), ("state_shell_question", json!({})), ("state_git_repository", json!({}))]);

    // Assert
    assert!(refused.iter().take(2).all(|result| is_refused(Some(result), "Commit")), "{refused:?}");
    assert_eq!(refused.get(2).and_then(|(state, _)| state.get("causedBy")), Some(&json!("user")), "it is still open: {refused:?}");
    assert_eq!(canceled.first().map(|(_, is_error)| *is_error), Some(false), "{canceled:?}");
    assert_eq!(canceled.get(1).and_then(|(state, _)| state.get("id")), Some(&Value::Null), "{canceled:?}");
    assert_eq!(canceled.get(2).and_then(|(state, _)| state.get("operations")), Some(&json!([])), "{canceled:?}");
    assert_eq!(session.repository.git(["rev-parse", "HEAD"]).ok(), Some(before));
}

/// Covers GITCHANGES-080, GITCHANGES-081, GITCHANGES-082, GITCHANGES-090, GITCHANGES-091, GITCHANGES-092, GITBASE-084 and GITBASE-087: an agent switches the
/// list view, filters the changes and reads the counts through MCP, and the dangerous stage-2 commands are refused with their permission named.
#[test]
fn serve_mcp_when_an_agent_uses_stage_two_should_switch_views_filter_and_be_refused_the_dangerous_commands() {
    // Arrange
    let session = AgentSession::new().expect("git works");
    let file = json!({ "path": session.repository.path("app/a.txt").to_string_lossy() });
    let names = |state: &Value| -> Vec<String> {
        let rows = state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        rows.iter().filter_map(|row| row.get("name")?.as_str().map(str::to_owned)).collect()
    };

    // Act: each command is a request of its own, and the trees it rebuilds in the background finish before the state is read.
    let toggled = session.call(&[("command_git_toggle-changes-list-view", json!({}))]);
    session.context.run_until_parked();
    let listed = session.call(&[("state_git_changes", json!({}))]);
    let filter_command = session.call(&[("command_git_set-changes-filter", json!({ "text": "A.TXT" }))]);
    session.context.run_until_parked();
    let filtered_command = session.call(&[("state_git_changes", json!({}))]);
    let restore_commands = session.call(&[
        ("command_git_set-changes-filter", json!({ "text": "" })),
        ("command_git_toggle-changes-filter", json!({})),
        ("command_git_toggle-changes-list-view", json!({})),
    ]);
    session.context.run_until_parked();
    let restored = session.call(&[("state_git_changes", json!({}))]);
    let refused = session.call(&[
        ("command_git_undo-changes", file.clone()),
        ("command_git_toggle-amend", json!({})),
        ("command_git_ignore-file", file),
        ("state_shell_question", json!({})),
    ]);

    // Assert
    for results in [&toggled, &listed, &filter_command, &filtered_command, &restore_commands, &restored] {
        assert!(results.iter().all(|(_, is_error)| !is_error), "{results:?}");
    }
    assert_eq!(listed.first().and_then(|(state, _)| state.get("view")), Some(&json!("list")));
    assert_eq!(names(&listed[0].0), ["a.txt", "b.txt", "outside.txt"], "one row per file, sorted by path: {:?}", listed[0].0);
    assert_eq!(filtered_command.first().and_then(|(state, _)| state.pointer("/filter/text")), Some(&json!("A.TXT")));
    assert_eq!(filtered_command.first().and_then(|(state, _)| state.pointer("/filter/isShown")), Some(&json!(true)));
    assert_eq!(
        filtered_command.first().and_then(|(state, _)| state.pointer("/sections/1/label")),
        Some(&json!("Changes (1 of 3)")),
        "{:?}",
        filtered_command[0].0
    );
    assert_eq!(names(&filtered_command[0].0), ["a.txt"], "the filter matches without regard to case: {:?}", filtered_command[0].0);
    assert_eq!(restored.first().and_then(|(state, _)| state.get("view")), Some(&json!("tree")));
    assert_eq!(restored.first().and_then(|(state, _)| state.get("filter")), Some(&Value::Null));
    assert!(is_refused(refused.first(), "Discard Unsaved Work"), "{refused:?}");
    assert!(is_refused(refused.get(1), "Commit"), "{refused:?}");
    assert!(is_refused(refused.get(2), "Change Closed Files"), "{refused:?}");
    assert_eq!(refused.get(3).and_then(|(state, _)| state.get("id")), Some(&Value::Null), "a refused command asks nothing");
}
