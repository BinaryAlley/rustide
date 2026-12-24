//! The behavior tests of adding files and folders through MCP alone, against a real workbench (specs/solution-explorer/file-operations.md): what an agent can
//! do (AGENTS.md rules 61 and 62), and which places are closed to it whatever the name is (FILEOP-212, GITBASE-098).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, LanguageHost,
    fixtures::{expect_other_threads, with_mcp_on},
};
use rustide_workspace::{
    HostLaunchOptions,
    fixtures::{FakeHostProgram, FakeLanguageHost, SampleSolutionFolder},
};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, row_key, tool_call, tool_result};

/// The tool that adds a file or opens the dialog for it.
pub(crate) const ADD_NEW_ITEM: &str = "command_solution-explorer_add-new-item";

/// The tool that adds a folder.
pub(crate) const ADD_NEW_FOLDER: &str = "command_solution-explorer_add-new-folder";

/// The tool that types in the dialog's name box.
const SET_NEW_ITEM_NAME: &str = "command_solution-explorer_set-new-item-name";

/// The tool of the dialog's Add button.
pub(crate) const CONFIRM_NEW_ITEM: &str = "command_solution-explorer_confirm-new-item";

/// The tool that stops the running operation.
const STOP_FILE_OPERATION: &str = "command_solution-explorer_stop-file-operation";

/// More items than are made before an agent's request arrives.
const MANY: usize = 5_000;

/// What an agent is told when what it starts would reach into Git's folder (GITBASE-098).
const REFUSAL: &str = "This did not run. AI agents cannot use Git's own data folder.";

/// What an agent is told when what it starts would reach outside its folders (MCPOPTIONS-059).
const OUTSIDE: &str = "This did not run. The file is outside the folders AI agents may use.";

/// A real workbench with a solution on disk, used by an agent through MCP and by a person.
pub(crate) struct FilesSession {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The workbench. Dropping it would end its services.
    pub(crate) workbench: Workbench,
    /// The agent's connection.
    client: ChannelAutomationClient,
}

impl FilesSession {
    /// Starts the workbench with the language host of `options`.
    ///
    /// # Errors
    ///
    /// Returns why it could not be created.
    fn new(options: HostLaunchOptions) -> Result<Self, String> {
        let context = TestAppContext::single();
        let workbench = context.update(|app| Workbench::create_with_git(app, options, git_that_reads_nothing())).map_err(|error| error.to_string())?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        Ok(Self { context, workbench, client })
    }

    /// Starts the workbench with the solution `files` open and loaded, as it is on disk now, without a language host.
    ///
    /// # Errors
    ///
    /// Returns why it could not be created.
    pub(crate) fn with_files(files: &SampleSolutionFolder) -> Result<Self, String> {
        let mut session = Self::without_files()?;
        session.open(files);
        Ok(session)
    }

    /// Starts the workbench as [`Self::with_files`] does, with `host` for its language services.
    ///
    /// # Errors
    ///
    /// Returns why it could not be created.
    pub(crate) fn with_host(files: &SampleSolutionFolder, host: &FakeLanguageHost) -> Result<Self, String> {
        let mut session = Self::without_files()?;
        expect_other_threads(&session.context);
        let client = host.client();
        session.context.update(|app| LanguageHost::set(app, client));
        session.open(files);
        Ok(session)
    }

    /// Starts the workbench as [`Self::with_files`] does, with the program of `options` for everything that a host does, also builds and restores.
    ///
    /// # Errors
    ///
    /// Returns why it could not be created.
    pub(crate) fn with_host_program(files: &SampleSolutionFolder, options: HostLaunchOptions) -> Result<Self, String> {
        let mut session = Self::new(options)?;
        expect_other_threads(&session.context);
        session.open(files);
        Ok(session)
    }

    /// Starts the workbench without a solution and with a language host that cannot be started.
    ///
    /// # Errors
    ///
    /// Returns why it could not be created.
    fn without_files() -> Result<Self, String> {
        Self::new(HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll")))
    }

    /// Opens the solution `files` as a person does and loads it as it is on disk now.
    fn open(&mut self, files: &SampleSolutionFolder) {
        let load = files.load();
        self.workbench.solution.update(&mut self.context, |service, service_context| service.open_load(load, service_context));
        files.finish_everything();
        self.context.run_until_parked();
    }

    /// Calls the tool `name` with `arguments` as the agent, lets what it started finish, and returns the text of the result and whether it is an error.
    pub(crate) fn call(&self, name: &str, arguments: &Value) -> (String, bool) {
        let responses = mcp_session(&self.context, &self.client, Vec::new(), &[tool_call(1, name, arguments)]);
        self.context.run_until_parked();
        let response = responses.first().cloned().unwrap_or_default();
        let text = response.pointer("/result/content/0/text").and_then(Value::as_str).map_or_else(|| response.to_string(), str::to_owned);
        (text, tool_result(Some(&response)).1)
    }

    /// Returns the state that the tool `name` reads.
    pub(crate) fn state(&self, name: &str) -> Value {
        serde_json::from_str(&self.call(name, &json!({})).0).unwrap_or_default()
    }

    /// Returns the operations that the state remembers, oldest first.
    fn operations(&self) -> Vec<Value> {
        self.state("state_solution-explorer_file-operations").get("operations").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Runs the command `id` with the arguments `pairs` as a person does, and lets what it started finish.
    pub(crate) fn run_as_a_person(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }
}

/// Returns the key of the node `below`, which begins with `/` or is empty, of the project `project` in the tree.
pub(crate) fn node(files: &SampleSolutionFolder, project: &str, below: &str) -> String {
    format!("project|{}{below}", files.project_path(project).to_string_lossy())
}

/// Returns every file and folder below `folder`, sorted.
fn everything_in(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(next) = folders.pop() {
        for path in fs::read_dir(next).into_iter().flatten().filter_map(Result::ok).map(|entry| entry.path()) {
            if path.is_dir() {
                folders.push(path.clone());
            }
            found.push(path);
        }
    }
    found.sort();
    found
}

/// Makes `link` lead to `folder`. Windows needs no special right for a junction, as it does for other links.
///
/// # Errors
///
/// Returns why it could not be made.
#[cfg(windows)]
fn link_folder(folder: &Path, link: &Path) -> io::Result<()> {
    use std::process::{Command, Stdio};

    let status = Command::new("cmd").args(["/c", "mklink", "/J"]).args([link, folder]).stdout(Stdio::null()).status()?;
    if status.success() { Ok(()) } else { Err(io::Error::other("mklink did not work")) }
}

/// Makes `link` lead to `folder`.
///
/// # Errors
///
/// Returns why it could not be made.
#[cfg(unix)]
fn link_folder(folder: &Path, link: &Path) -> io::Result<()> {
    use std::os::unix::fs::symlink;

    symlink(folder, link)
}

/// Covers FILEOP-022 to FILEOP-031, FILEOP-210, FILEOP-213 and FILEOP-214 through MCP (AGENTS.md rules 61 and 62).
#[test]
fn serve_mcp_when_an_agent_adds_files_and_folders_should_make_them_and_tell_how_it_ended() {
    // Arrange
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let session = FilesSession::with_files(&files).expect("the session can be set up");
    let text = |name: &str| fs::read_to_string(files.path(name)).unwrap_or_default().replace("\r\n", "\n");

    // Act
    let results = [
        session.call(ADD_NEW_ITEM, &json!({ "node": node(&files, "Sample.Library", "/Models"), "name": "Order.cs" })),
        session.call(ADD_NEW_ITEM, &json!({ "node": node(&files, "Sample.Standard", ""), "name": "IOrder.cs" })),
        session.call(ADD_NEW_ITEM, &json!({ "node": node(&files, "Sample.Library", ""), "name": ".gitignore" })),
        session.call(ADD_NEW_FOLDER, &json!({ "node": node(&files, "Sample.Library", "") })),
        session.call(ADD_NEW_ITEM, &json!({ "node": node(&files, "Sample.Library", "") })),
    ];
    let dialog = session.state("state_solution-explorer_new-item");
    let from_the_dialog = [session.call(SET_NEW_ITEM_NAME, &json!({ "name": "notes.txt" })), session.call(CONFIRM_NEW_ITEM, &json!({}))];
    let operations = session.state("state_solution-explorer_file-operations");

    // Assert
    assert!(results.iter().chain(&from_the_dialog).all(|(_, is_error)| !is_error), "{results:?} {from_the_dialog:?}");
    assert_eq!(text("Sample.Library/Models/Order.cs"), "namespace Sample.Library.Models;\n\ninternal class Order\n{\n}\n");
    assert_eq!(text("Sample.Standard/IOrder.cs"), "namespace Sample.Standard\n{\n    internal interface IOrder\n    {\n    }\n}\n");
    assert!([".gitignore", "notes.txt"].iter().all(|name| files.path(&format!("Sample.Library/{name}")).is_file()));
    assert!(files.path("Sample.Library/NewFolder1").is_dir());
    assert_eq!(dialog, json!({ "folder": "Sample.Library/", "name": "Class1.cs", "message": null, "isAddEnabled": true }));
    let ended: Vec<&Value> =
        operations.get("operations").and_then(Value::as_array).map_or_else(Vec::new, |all| all.iter().filter_map(|one| one.get("result")).collect());
    assert_eq!(ended, [&json!("succeeded"); 5], "{operations}");
}

/// Covers FILEOP-212 with GITBASE-098: what an agent would add is checked as a path. Where its name shows that it lies in Git's folder, the command itself is
/// refused.
#[test]
fn serve_mcp_when_an_agent_adds_something_in_gits_folder_should_refuse_and_change_nothing() {
    for has_repository in [false, true] {
        // Arrange
        let files = SampleSolutionFolder::new(0).expect("the files can be written");
        if has_repository {
            fs::create_dir_all(files.path("Sample.Library/.git/hooks")).expect("the folder can be made");
        }
        let session = FilesSession::with_files(&files).expect("the session can be set up");
        let before = everything_in(&files.path(""));
        let ignores_letter_case = files.path("SAMPLE.LIBRARY").exists();
        let mut cases = vec![
            (ADD_NEW_ITEM, "", ".git"),
            (ADD_NEW_ITEM, "", ".git/"),
            (ADD_NEW_ITEM, "", ".git/hooks/post-commit"),
            (ADD_NEW_ITEM, "", "Data\\.git\\config"),
            (ADD_NEW_ITEM, "/Models", "Order.cs, .git/config"),
            (ADD_NEW_FOLDER, "", ".git"),
        ];
        if ignores_letter_case {
            cases.push((ADD_NEW_ITEM, "", ".GIT/hooks/post-commit"));
        }

        for (tool, below, name) in cases {
            // Act
            let (text, is_error) = session.call(tool, &json!({ "node": node(&files, "Sample.Library", below), "name": name }));

            // Assert
            assert!(is_error && text.contains(REFUSAL), "case: {tool} {below} {name}, a repository: {has_repository}: {text}");
            assert_eq!(everything_in(&files.path("")), before, "case: {tool} {below} {name}, a repository: {has_repository}");
        }
    }
}

/// Covers FILEOP-212 and FILEOP-213 with GITBASE-098: only the disk knows where a link leads, so the command may have started by then. The operation fails with
/// the reason, and nothing at all is made, also not what the same list names beside the link.
#[test]
fn serve_mcp_when_an_agent_adds_something_behind_a_link_to_gits_folder_should_fail_the_operation_and_change_nothing() {
    // Arrange
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let hooks = files.path("Sample.Library/.git/hooks");
    fs::create_dir_all(&hooks).expect("the folder can be made");
    fs::write(hooks.join("pre-commit"), "the user's\n").expect("the file can be written");
    link_folder(&hooks, &files.path("Sample.Library/Linked")).expect("the link can be made");
    let session = FilesSession::with_files(&files).expect("the session can be set up");
    let contents = || everything_in(&files.path("")).into_iter().map(|path| (fs::read(&path).ok(), path)).collect::<Vec<_>>();
    let before = contents();
    let cases = [
        (ADD_NEW_ITEM, "/Linked", "post-commit", "post-commit"),
        (ADD_NEW_FOLDER, "/Linked", "more", "more"),
        (ADD_NEW_ITEM, "", "Linked/new/post-commit", "post-commit"),
        (ADD_NEW_ITEM, "", "Order.cs, Data/, Linked/post-commit", "post-commit"),
    ];

    for (index, (tool, below, name, refused_item)) in cases.into_iter().enumerate() {
        // Act
        let (text, _) = session.call(tool, &json!({ "node": node(&files, "Sample.Library", below), "name": name }));

        // Assert
        let operations = session.operations();
        let last = operations.last().cloned().unwrap_or_default();
        assert_eq!(operations.len(), index + 1, "case: {tool} {below} {name}: {text}");
        assert_eq!(last.get("result"), Some(&json!("failed")), "case: {tool} {below} {name}: {text}");
        assert_eq!(last.get("failures"), Some(&json!([{ "item": refused_item, "reason": REFUSAL }])), "case: {tool} {below} {name}: {text}");
        assert_eq!(contents(), before, "case: {tool} {below} {name}");
    }
}

/// Covers FILEOP-213 and AGENTS.md rules 22 and 61: an agent stops the running operation without any permission, whether it names the number or not.
#[test]
fn serve_mcp_when_an_agent_stops_an_operation_should_keep_what_is_done_and_say_how_far_it_came() {
    for names_the_operation in [false, true] {
        // Arrange
        let files = SampleSolutionFolder::new(0).expect("the files can be written");
        let session = FilesSession::with_files(&files).expect("the session can be set up");
        let before = everything_in(&files.path("")).len();
        let names: Vec<String> = (0..MANY).map(|index| format!("New{index:04}/")).collect();
        let arguments = CommandArguments::default().with("node", node(&files, "Sample.Library", "")).with("name", names.join(","));
        let started = session.context.update(|app| CommandDispatcher::run(CommandId::new("solution-explorer.add-new-item"), &arguments, app));
        let CommandOutcome::Started { operation } = started else { panic!("the operation did not start: {started:?}") };
        let number = if names_the_operation { json!({ "number": operation.to_string() }) } else { json!({}) };

        // Act
        let (text, is_error) = session.call(STOP_FILE_OPERATION, &number);

        // Assert
        let last = session.operations().pop().unwrap_or_default();
        let done = last.get("done").and_then(Value::as_u64).and_then(|done| usize::try_from(done).ok());
        let made = everything_in(&files.path("")).len() - before;
        assert!(!is_error, "{text}");
        assert_eq!((last.get("number"), last.get("result")), (Some(&json!(operation)), Some(&json!("stopped"))), "{last}");
        assert_eq!(last.get("total"), Some(&json!(MANY)));
        assert_eq!(done, Some(made), "what is done stays done");
        assert!(made < MANY, "{made} items were made");
    }
}

/// Covers FILEOP-213: an agent is told when there is nothing to stop.
#[test]
fn serve_mcp_when_an_agent_stops_what_does_not_run_should_refuse_with_a_sentence() {
    // Arrange
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let session = FilesSession::with_files(&files).expect("the session can be set up");
    session.call(ADD_NEW_FOLDER, &json!({ "node": node(&files, "Sample.Library", "") }));
    let operations = session.operations();
    let ended = operations.first().and_then(|operation| operation.get("number")).map_or_default(Value::to_string);

    for arguments in [json!({}), json!({ "number": ended }), json!({ "number": "999" })] {
        // Act
        let (text, is_error) = session.call(STOP_FILE_OPERATION, &arguments);

        // Assert
        let outcome: Value = serde_json::from_str(&text).unwrap_or_default();
        let message = outcome.get("message").and_then(Value::as_str).unwrap_or_default();
        assert!(is_error && message.ends_with('.'), "case: {arguments}: {text}");
        assert_eq!(session.operations(), operations, "case: {arguments}");
    }
}

/// Covers FILEOP-212 with GITBASE-098 for the dialog: who typed the name makes no difference, only who adds it.
#[test]
fn serve_mcp_when_an_agent_confirms_a_name_of_gits_folder_should_refuse_what_a_person_may_do() {
    // Arrange
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let session = FilesSession::with_files(&files).expect("the session can be set up");
    let key = node(&files, "Sample.Library", "");
    session.run_as_a_person("solution-explorer.add-new-item", &[("node", &key)]);
    session.run_as_a_person("solution-explorer.set-new-item-name", &[("name", ".git")]);

    // Act
    let (text, is_error) = session.call(CONFIRM_NEW_ITEM, &json!({}));

    // Assert
    let is_there = || files.path("Sample.Library/.git").is_file();
    let after_the_agent = is_there();
    let dialog = session.state("state_solution-explorer_new-item");
    session.run_as_a_person("solution-explorer.confirm-new-item", &[]);
    assert!(is_error && text.contains(REFUSAL), "{text}");
    assert_eq!(dialog.get("name"), Some(&json!(".git")), "the dialog is still open for the person");
    assert_eq!((after_the_agent, is_there()), (false, true));
}

/// Covers FILEOP-212, MCPOPTIONS-059 and AGENTS.md rule 63: a project of the solution can lie outside the folders an agent may use, and then nothing is added
/// to it.
#[test]
fn serve_mcp_when_the_project_lies_outside_the_agents_folders_should_refuse() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let solution = root.path().join("solution").join("Shop.slnx");
    let inside = root.path().join("solution").join("Inside").join("Inside.csproj");
    // Written as the solution file leads to it, because that is how the language host is asked for it.
    let outside = root.path().join("solution").join("..").join("outside").join("Outside.csproj");
    let projects = r#"<Solution><Project Path="Inside/Inside.csproj" /><Project Path="../outside/Outside.csproj" /></Solution>"#;
    for (path, text) in [(&inside, "<Project />"), (&outside, "<Project />"), (&solution, projects)] {
        fs::create_dir_all(path.parent().expect("every file is in a folder")).expect("the folder can be made");
        fs::write(path, text).expect("the file can be written");
    }
    let host = FakeHostProgram::reporting(&[(&inside, Vec::new()), (&outside, Vec::new())]).expect("the program can be written");
    let session = FilesSession::new(host.launch_options()).expect("the session can be set up");
    open_solution_as_a_person(&session.context, &session.workbench, &solution).expect("the solution opens");
    let tree = session.state("state_solution-explorer_tree");
    let key = |project: &str| row_key(&tree, project).unwrap_or_default();

    // Act
    let refused = [
        session.call(ADD_NEW_ITEM, &json!({ "node": key("Outside"), "name": "Order.cs" })),
        session.call(ADD_NEW_FOLDER, &json!({ "node": key("Outside"), "name": "Data" })),
    ];
    let allowed = session.call(ADD_NEW_FOLDER, &json!({ "node": key("Inside"), "name": "Data" }));

    // Assert
    let after_the_agent = everything_in(&root.path().join("outside"));
    session.run_as_a_person("solution-explorer.add-new-folder", &[("node", &key("Outside")), ("name", "Data")]);
    assert!(!allowed.1, "{allowed:?}");
    assert!(root.path().join("solution").join("Inside").join("Data").is_dir());
    assert!(refused.iter().all(|(text, is_error)| *is_error && text.contains(OUTSIDE)), "{refused:?}");
    assert_eq!(after_the_agent, [root.path().join("outside").join("Outside.csproj")]);
    assert!(root.path().join("outside").join("Data").is_dir(), "a person is not limited");
}

/// Covers FILEOP-212 and MCPOPTIONS-059 for the dialog: its first name and what an agent types are looked for on the disk, so an agent gets no dialog where it
/// may not look, and cannot type in the one that a person opened there.
#[test]
fn serve_mcp_when_an_agent_uses_the_dialog_outside_its_folders_should_refuse() {
    // Arrange
    let root = TempDir::new().expect("a temporary folder can be created");
    let solution = root.path().join("solution").join("Shop.slnx");
    let outside = root.path().join("solution").join("..").join("outside").join("Outside.csproj");
    let projects = r#"<Solution><Project Path="../outside/Outside.csproj" /></Solution>"#;
    for (path, text) in [(&outside, "<Project />"), (&solution, projects)] {
        fs::create_dir_all(path.parent().expect("every file is in a folder")).expect("the folder can be made");
        fs::write(path, text).expect("the file can be written");
    }
    let host = FakeHostProgram::reporting(&[(&outside, Vec::new())]).expect("the program can be written");
    let session = FilesSession::new(host.launch_options()).expect("the session can be set up");
    open_solution_as_a_person(&session.context, &session.workbench, &solution).expect("the solution opens");
    let key = row_key(&session.state("state_solution-explorer_tree"), "Outside").expect("the project is in the tree");
    let dialog = || session.state("state_solution-explorer_new-item");

    // Act
    let opened = session.call(ADD_NEW_ITEM, &json!({ "node": key }));
    let after_opening = dialog();
    session.run_as_a_person("solution-explorer.add-new-item", &[("node", &key)]);
    let of_the_person = dialog();
    let typed = session.call(SET_NEW_ITEM_NAME, &json!({ "name": "Outside.csproj" }));

    // Assert
    assert!(opened.1 && opened.0.contains(OUTSIDE), "{opened:?}");
    assert_eq!(after_opening, Value::Null);
    assert!(typed.1 && typed.0.contains(OUTSIDE), "{typed:?}");
    assert_eq!((dialog(), of_the_person.is_object()), (of_the_person, true));
}
