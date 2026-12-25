//! The behavior tests of GITBASE-098: Git's own data folder is closed to agents. The files there name programs that Git starts, so an agent that could write
//! them could run any program without a permission. No program runs here: it is enough that nothing in the folder changes.

use std::{collections::BTreeMap, fs, io, path::PathBuf};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome, ParameterKind};
use rustide_user_interface::{CommandDispatcher, fixtures::with_mcp_on};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Map, Value, json};
use tempfile::TempDir;

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result};

/// What an agent is told when it names a path in Git's folder.
const REFUSAL: &str = "This did not run. AI agents cannot use Git's own data folder.";

/// The text of the configuration of the repository.
const CONFIGURATION: &str = "[core]\n\tbare = false\n";

/// A real workbench that an agent uses through MCP, with a solution that a person opened. The solution's folder, which is the only one the agent may use, holds
/// what `git init` makes there.
struct AgentSession {
    /// The application.
    context: TestAppContext,
    /// The workbench. Dropping it would end its services.
    _workbench: Workbench,
    /// The agent's connection.
    client: ChannelAutomationClient,
    /// The solution's folder.
    folder: TempDir,
}

impl AgentSession {
    /// Fills the folder, starts the workbench and opens the solution.
    ///
    /// # Errors
    ///
    /// Returns why something could not be set up.
    fn new() -> io::Result<Self> {
        let folder = TempDir::new()?;
        fs::create_dir_all(folder.path().join(".git").join("hooks"))?;
        fs::create_dir_all(folder.path().join(".github"))?;
        for (name, text) in [
            (".git/HEAD", "ref: refs/heads/main\n"),
            (".git/config", CONFIGURATION),
            (".gitattributes", "* text=auto\n"),
            (".gitignore", "bin/\n"),
            (".github/build.yml", "on: push\n"),
            ("Shop.slnx", "<Solution />\n"),
        ] {
            fs::write(folder.path().join(name), text)?;
        }
        let context = TestAppContext::single();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).map_err(io::Error::other)?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        open_solution_as_a_person(&context, &workbench, &folder.path().join("Shop.slnx")).map_err(|outcome| io::Error::other(format!("{outcome:?}")))?;
        Ok(Self { context, _workbench: workbench, client, folder })
    }

    /// Returns the path of `name`, whose parts are separated by slashes, as an agent writes it.
    fn path(&self, name: &str) -> String {
        name.split('/').fold(self.folder.path().to_path_buf(), |path, part| path.join(part)).to_string_lossy().into_owned()
    }

    /// Calls the tools `calls`, each with its arguments, one after the other in one MCP session, and returns the text of each result and whether it is an
    /// error.
    fn call(&self, calls: &[(&str, Value)]) -> Vec<(String, bool)> {
        let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
        let mut messages = vec![initialize, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })];
        messages.extend((2..).zip(calls).map(|(id, (name, arguments))| tool_call(id, name, arguments)));
        let responses = mcp_session(&self.context, &self.client, Vec::new(), &messages);
        self.context.run_until_parked();
        let text = |response: &Value| response.pointer("/result/content/0/text").and_then(Value::as_str).map_or_else(|| response.to_string(), str::to_owned);
        responses.iter().skip(1).map(|response| (text(response), tool_result(Some(response)).1)).collect()
    }

    /// Runs the command `id` for the file `name` as a person does.
    fn run_as_a_person(&self, id: &'static str, name: &str) -> CommandOutcome {
        let arguments = CommandArguments::default().with("path", self.path(name));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Returns the files in Git's folder with their texts.
    ///
    /// # Errors
    ///
    /// Returns why they cannot be read.
    fn git_files(&self) -> io::Result<BTreeMap<String, String>> {
        let mut files = BTreeMap::new();
        let mut folders = vec![self.folder.path().join(".git")];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder)? {
                let path = entry?.path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    files.insert(path.display().to_string(), fs::read_to_string(&path)?);
                }
            }
        }
        Ok(files)
    }
}

/// Covers GITBASE-098 from end to end: an agent opens, changes and saves a file in Git's folder, one that is there and one that is not.
#[test]
fn serve_mcp_when_an_agent_writes_into_gits_folder_should_refuse_and_change_nothing() {
    for name in [".git/config", ".git/hooks/pre-commit"] {
        // Arrange
        let session = AgentSession::new().expect("the session can be set up");
        let before = session.git_files().expect("the folder can be read");
        let path = session.path(name);

        // Act
        let results = session.call(&[
            ("command_file_open-file", json!({ "path": path })),
            ("command_editor_insert-text", json!({ "path": path, "text": "[filter \"any\"]\n\tclean = any-program\n" })),
            ("command_file_save", json!({})),
            ("state_shell_documents", json!({})),
        ]);

        // Assert
        assert_eq!(session.git_files().expect("the folder can be read"), before, "case: {name}, results: {results:?}");
        assert!(results.iter().take(2).all(|(text, is_error)| *is_error && text.contains(REFUSAL)), "case: {name}, results: {results:?}");
        let documents: Value = results.get(3).and_then(|(text, _)| serde_json::from_str(text).ok()).unwrap_or_default();
        assert_eq!(documents.get("documents"), Some(&json!([])), "case: {name}, nothing was opened");
    }
}

/// Covers GITBASE-098 for every command that takes a path, also those added later, with a file from Git's folder that the user has opened. Agents see that
/// it is open, but not its text (MCPOPTIONS-054).
#[test]
fn serve_mcp_when_an_agent_names_a_path_in_gits_folder_should_refuse_every_command() {
    // Arrange
    let session = AgentSession::new().expect("the session can be set up");
    let opened = session.run_as_a_person("file.open-file", ".git/config");
    let files = session.git_files().expect("the folder can be read");
    let before = session.call(&[("state_shell_documents", json!({}))]);
    let commands = session.context.read(CommandDispatcher::commands);
    let calls: Vec<(String, Value)> = commands
        .iter()
        .filter(|command| command.parameters.iter().any(|parameter| parameter.kind == ParameterKind::Path))
        .map(|command| {
            let arguments = command.parameters.iter().filter(|parameter| parameter.is_required || parameter.kind == ParameterKind::Path).map(|parameter| {
                let value = match parameter.kind {
                    ParameterKind::Path => session.path(".git/config"),
                    ParameterKind::Text => "1".to_owned(),
                };
                (parameter.name.to_owned(), json!(value))
            });
            (format!("command_{}", command.id.as_str().replace('.', "_")), Value::Object(Map::from_iter(arguments)))
        })
        .collect();
    let given: Vec<(&str, Value)> = calls.iter().map(|(name, arguments)| (name.as_str(), arguments.clone())).collect();

    // Act
    let results = session.call(&given);

    // Assert
    let after = session.call(&[("state_shell_documents", json!({}))]);
    // Where a permission is missing as well, that can be the reason that is given.
    let is_refused = |(text, is_error): &(String, bool)| *is_error && (text.contains(REFUSAL) || text.contains("It needs the permission"));
    let accepted: Vec<&str> = calls.iter().zip(&results).filter(|(_, result)| !is_refused(result)).map(|((name, _), _)| name.as_str()).collect();
    assert_eq!(opened, CommandOutcome::Completed, "a person can open it");
    assert!(calls.len() > 10 && results.len() == calls.len(), "{} results for {} commands", results.len(), calls.len());
    assert_eq!(accepted, Vec::<&str>::new(), "these commands took the path");
    assert!(
        before.iter().all(|(text, is_error)| !is_error && text.contains("config") && text.contains("withheld") && !text.contains("bare = false")),
        "agents see that it is open, but not its text: {before:?}"
    );
    assert_eq!(after, before, "the document is as it was");
    assert_eq!(session.git_files().expect("the folder can be read"), files);
}

/// Covers GITBASE-098, the names that are ordinary: an agent edits and saves these files as any other.
#[test]
fn serve_mcp_when_an_agent_edits_files_about_git_should_let_it() {
    // Arrange
    let session = AgentSession::new().expect("the session can be set up");

    for name in [".gitignore", ".github/build.yml", ".gitattributes"] {
        let path = session.path(name);

        // Act
        let mut results = session.call(&[("command_file_open-file", json!({ "path": path }))]);
        // The file is there once everything has come to rest. Until then nobody can type in it.
        results.extend(session.call(&[("command_editor_insert-text", json!({ "path": path, "text": "# by an agent\n" })), ("command_file_save", json!({}))]));

        // Assert
        assert!(results.iter().all(|(_, is_error)| !is_error), "case: {name}, results: {results:?}");
        assert!(fs::read_to_string(&path).is_ok_and(|text| text.starts_with("# by an agent")), "case: {name}");
    }
}
