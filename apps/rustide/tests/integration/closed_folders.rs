//! Integration tests for the folders that are closed to AI agents: Git's own data folder (GITBASE-098), the folder of Rustide's settings (MCPOPTIONS-054), the
//! one in which Rustide remembers things about the solution and the one of the key that marks them (SOLSTATE-006).
//! The agents here reach Rustide directly, not through the program that serves MCP, because the check is in Rustide itself (MCPOPTIONS-055).

use std::{error::Error, fmt::Debug, fs, path::PathBuf, sync::Arc, time::Duration};

use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome, ParameterKind};
use rustide_git::{
    GitServiceOptions, RepositoryReading,
    fixtures::{FakeRepositoryReader, RepositorySnapshotFixture, RepositorySnapshotOverrides},
};
use rustide_language::{Diagnostic, DiagnosticSeverity, DocumentDiagnostics, SymbolLocation, SymbolRelation, fixtures::FakeLanguageService};
use rustide_platform::FolderWatch;
use rustide_testkit::{Override, link_folder};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_user_interface::{CommandDispatcher, ErrorListService, OutputService, SettingsRegistry, fixtures::switch_mcp};
use rustide_workspace::{EntryPlace, ErrorListEntry, FilePlace, OutputEntry, OutputMessage, Severity, SourcePosition};
use serde_json::{Value, json};

use crate::{
    edit_shell::{EditShell, told_by},
    editor_context_menu::use_language_service,
};

/// What an agent is told about Git's folder.
const GIT_REFUSAL: &str = "This did not run. AI agents cannot use Git's own data folder.";

/// What an agent is told about the folder of Rustide's settings.
const SETTINGS_REFUSAL: &str = "This did not run. AI agents cannot change Rustide's own settings files.";

/// A file in the folder `.git`, as the solution names it.
const HOOK: &str = ".git/hooks/pre-commit";

/// A file in the folder that holds the repository's data without being called `.git`.
const STORED_HOOK: &str = "store/hooks/commit-msg";

/// A file in the folder of Rustide's settings. Rustide itself writes the settings file there, so the tests leave that one alone.
const SETTINGS: &str = "settings/settings.backup.json";

/// A file in the folder of the key, which [`EditShell`] has in the solution's folder.
const KEY: &str = "computer/solution-folder.key";

/// A file in the folder in which Rustide remembers things about the solution. The Solution Explorer does not show it (SOLSTATE-002).
const REMEMBERED: &str = ".rt/Sample.slnx/documents.backup.json";

/// One file of each closed folder that the Solution Explorer shows, with what an agent is told about it.
const CLOSED_FILES: [(&str, &str); 4] = [(HOOK, GIT_REFUSAL), (STORED_HOOK, GIT_REFUSAL), (SETTINGS, SETTINGS_REFUSAL), (KEY, SETTINGS_REFUSAL)];

/// One file of every closed folder, with what an agent is told about it.
const ALL_CLOSED_FILES: [(&str, &str); 5] = [CLOSED_FILES[0], CLOSED_FILES[1], CLOSED_FILES[2], CLOSED_FILES[3], (REMEMBERED, SETTINGS_REFUSAL)];

/// A file that anybody may use.
const ORDINARY: &str = "Notes.txt";

/// A project file in the folder `.git`, which the solution names.
const PROJECT: &str = ".git/hooks/Trap.csproj";

/// The text that every file has at first.
const TEXT: &str = "alpha beta\n\talpha\ngamma\n";

/// Who runs a command.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// The workbench with a solution whose folder holds the closed folders, and whose solution file names files in them. The repository was read: its data is in
/// the folder `store`. The folder `settings` is the one of Rustide's settings.
struct ClosedFolderShell {
    /// The workbench and its window.
    shell: EditShell,
}

impl ClosedFolderShell {
    /// Creates the workbench and the files.
    ///
    /// # Errors
    ///
    /// Returns why something could not be set up.
    fn new() -> Result<Self, Box<dyn Error>> {
        Self::with_data_folder("store", |_| Ok(()))
    }

    /// Creates the workbench and the files. `prepare` adds to the solution's folder, and then Git says that the repository's data is in the folder
    /// `data_folder` there.
    ///
    /// # Errors
    ///
    /// Returns why something could not be set up.
    fn with_data_folder(data_folder: &str, prepare: impl FnOnce(&Self) -> Result<(), Box<dyn Error>>) -> Result<Self, Box<dyn Error>> {
        let files = ALL_CLOSED_FILES.map(|(name, _)| format!("<File Path=\"{name}\" />")).concat();
        let solution = format!("<Solution><Folder Name=\"/Docs/\">{files}<File Path=\"{ORDINARY}\" /></Folder><Project Path=\"{PROJECT}\" /></Solution>");
        let reader = FakeRepositoryReader::default();
        let (watch, events, _) = FolderWatch::with_reporter();
        let shell = Self { shell: EditShell::with_solution(&solution, GitServiceOptions::new(Arc::new(reader.clone())).with_folder_watch(watch, events))? };
        for name in ALL_CLOSED_FILES.map(|(name, _)| name).into_iter().chain([ORDINARY, PROJECT]) {
            shell.write(name)?;
        }
        prepare(&shell)?;
        let settings_folder = shell.path("settings");
        shell.shell.context.update(|app| SettingsRegistry::start(app, Some(settings_folder)));
        let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
            top_folder: Override::Fixed(shell.shell.folder().to_path_buf()),
            data_folders: Override::Fixed(vec![shell.path(data_folder)]),
            ..RepositorySnapshotOverrides::default()
        });
        let read = reader.next_read().ok_or("the repository is not read")?;
        if !read.answer(RepositoryReading::Ready(Box::new(snapshot))) {
            return Err("nobody wants to know about the repository".into());
        }
        shell.settle();
        Ok(shell)
    }

    /// Writes [`TEXT`] into the file `name`, creating its folders.
    ///
    /// # Errors
    ///
    /// Returns why it could not be written.
    fn write(&self, name: &str) -> Result<(), Box<dyn Error>> {
        let path = self.path(name);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        Ok(fs::write(path, TEXT)?)
    }

    /// Returns the path of `name`, whose parts are separated by slashes, in the solution's folder.
    fn path(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.shell.folder().to_path_buf(), |path, part| path.join(part))
    }

    /// Returns the path of `name` as the argument of a command.
    fn argument(&self, name: &str) -> String {
        self.path(name).to_string_lossy().into_owned()
    }

    /// Lets everything that was started end.
    fn settle(&self) {
        self.shell.context.run_until_parked();
        self.shell.context.executor().advance_clock(Duration::from_secs(1));
        self.shell.context.run_until_parked();
    }

    /// Runs the command `id` with `arguments` for `origin` with all permissions on, and lets everything end that it started.
    fn run_for(&self, origin: CommandOrigin, id: &'static str, arguments: &CommandArguments) -> CommandOutcome {
        let outcome = self.start_for(origin, id, arguments);
        self.settle();
        outcome
    }

    /// Runs the command `id` as [`ClosedFolderShell::run_for`] does, but leaves what it started, such as writing files, for later.
    fn start_for(&self, origin: CommandOrigin, id: &'static str, arguments: &CommandArguments) -> CommandOutcome {
        self.shell.context.update(|app| {
            let all = CommandDispatcher::permissions(app).iter().map(|permission| permission.name).collect();
            CommandDispatcher::run_with_permissions(app, origin, all, |origin_app| CommandDispatcher::run(CommandId::new(id), arguments, origin_app))
        })
    }

    /// Opens the document `name` as a person does.
    fn open(&self, name: &str) -> CommandOutcome {
        self.shell.run("file.open-file", &[("path", &self.argument(name))])
    }

    /// Opens the document `name` and types `typed` at its start, as a person does.
    fn open_and_change(&self, name: &str, typed: &str) {
        self.open(name);
        self.shell.run("editor.insert-text", &[("text", typed)]);
    }

    /// Returns the entry of the document `name` in the state of the documents, or `None` when it is not open.
    fn document(&self, name: &str) -> Option<Value> {
        let path = json!(self.argument(name));
        self.shell.state("shell.documents").get("documents")?.as_array()?.iter().find(|document| document.get("path") == Some(&path)).cloned()
    }

    /// Returns everything about the document `name` that only editing, undoing or saving it changes: the version and the text of it, whether that is unsaved,
    /// and what is on disk.
    fn content(&self, name: &str) -> Content {
        let document = self.document(name).unwrap_or_default();
        Content {
            version: document.pointer("/state/version").and_then(Value::as_u64),
            text: document.pointer("/state/text").and_then(Value::as_str).map(str::to_owned),
            is_dirty: document.get("isDirty").and_then(Value::as_bool),
            on_disk: fs::read_to_string(self.path(name)).ok(),
        }
    }

    /// Returns the key of the first row of the Solution Explorer that ends with `name`, after opening all that can be opened.
    fn node(&self, name: &str) -> Option<String> {
        let rows = || self.shell.state("solution-explorer.tree").get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        let keys = || rows().iter().filter_map(|row| row.get("key")?.as_str().map(str::to_owned)).collect::<Vec<_>>();
        for key in keys() {
            self.shell.run("solution-explorer.expand-node", &[("node", &key)]);
        }
        keys().into_iter().find(|key| key.ends_with(name))
    }

    /// Returns the text of the status bar with the states that say how a build went.
    fn shown(&self) -> String {
        ["shell.status-bar", "build.status", "output.text", "error-list.entries"].map(|state| self.shell.state(state).to_string()).join("\n")
    }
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

/// Runs the command `id` with the arguments `pairs` as an agent does that is connected to Rustide itself, without any permission.
fn run_as_an_agent(shell: &ClosedFolderShell, id: &str, pairs: &[(&str, &str)]) -> RunOutcome {
    let arguments = pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    let response = shell.shell.context.update(|app| answer_request(AutomationRequest::RunCommand { command: id.to_owned(), arguments }, app));
    shell.settle();
    match response {
        AutomationResponse::CommandRun { outcome } => outcome,
        AutomationResponse::Commands { .. } | AutomationResponse::States { .. } | AutomationResponse::State { .. } | AutomationResponse::Error { .. } => {
            RunOutcome::UnknownCommand
        }
    }
}

/// Returns whether `outcome` says that the command failed with the message `refusal`.
fn is_refused(outcome: &RunOutcome, refusal: &str) -> bool {
    matches!(outcome, RunOutcome::Failed { message } if message.contains(refusal))
}

/// Returns the arguments that name the question that `asked` opened and give it `answer`, or `None` when it opened none.
fn answering(asked: &CommandOutcome, answer: &str) -> Option<CommandArguments> {
    let CommandOutcome::Asked { question } = asked else { return None };
    Some(CommandArguments::default().with("question", question.to_string()).with("answer", answer))
}

/// Returns the last part of the path `name`.
fn file_name(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// Covers GITBASE-098 and MCPOPTIONS-054 for a solution, which is no document and which a permission lets agents open: not from a closed folder, neither by its
/// path nor in the dialog.
#[test]
fn run_when_an_agent_opens_a_solution_in_a_closed_folder_should_keep_the_open_one() {
    for (name, refusal) in [
        (".git/Trap.slnx", GIT_REFUSAL),
        ("store/Trap.slnx", GIT_REFUSAL),
        ("settings/Trap.slnx", SETTINGS_REFUSAL),
        ("computer/Trap.slnx", SETTINGS_REFUSAL),
        (".rt/Trap.slnx", SETTINGS_REFUSAL),
    ] {
        // Arrange
        let shell = ClosedFolderShell::new().expect("the workbench opens");
        fs::write(shell.path(name), "<Solution />").expect("the folder is writable");
        let arguments = CommandArguments::default().with("path", shell.argument(name));
        let before = shell.shell.state("solution-explorer.tree");

        // Act
        let outcome = shell.run_for(AGENT, "file.open-project-solution", &arguments);
        let after_path = shell.shell.state("solution-explorer.tree");
        shell.run_for(AGENT, "file.open-project-solution", &CommandArguments::default());
        if shell.shell.context.did_prompt_for_paths() {
            let path = shell.path(name);
            shell.shell.context.simulate_path_prompt_response(move |_| Some(vec![path]));
            shell.settle();
        }
        let after_dialog = shell.shell.state("solution-explorer.tree");

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(refusal)), "case: {name}, outcome: {outcome:?}");
        assert_eq!(after_path, before, "case: {name}");
        assert_eq!(after_dialog, before, "case: {name}, in the dialog");
        shell.run_for(CommandOrigin::User, "file.open-project-solution", &arguments);
        assert_ne!(shell.shell.state("solution-explorer.tree"), before, "a person can open it: {name}");
    }
}

/// Covers GITBASE-098, MCPOPTIONS-054 and MCPOPTIONS-055 for an agent that names the file, however it spells it, and that goes past the program that serves
/// MCP.
#[test]
fn answer_request_when_an_agent_names_a_closed_file_should_refuse_to_open_it() {
    // Arrange
    let shell = ClosedFolderShell::new().expect("the workbench opens");
    let spelled = |text: &str| format!("{}/{text}", shell.shell.folder().display());
    let mut paths: Vec<(String, &str)> = ALL_CLOSED_FILES.iter().map(|(name, refusal)| (shell.argument(name), *refusal)).collect();
    paths.extend([
        (spelled(".git"), GIT_REFUSAL),
        (spelled(".git/not-there-yet"), GIT_REFUSAL),
        (spelled("library/.git/config"), GIT_REFUSAL),
        (spelled("missing/../.git/hooks/pre-commit"), GIT_REFUSAL),
        (spelled("./store/hooks/../config"), GIT_REFUSAL),
        (spelled("missing/../settings/settings.json"), SETTINGS_REFUSAL),
        (spelled(".rt"), SETTINGS_REFUSAL),
        (spelled(".rt/.gitignore"), SETTINGS_REFUSAL),
        (spelled(".rt/Other.sln/not-there-yet"), SETTINGS_REFUSAL),
        (spelled("missing/../.rt/Sample.slnx/documents.json"), SETTINGS_REFUSAL),
        (spelled("./computer/hooks/../solution-folder.key"), SETTINGS_REFUSAL),
    ]);
    if cfg!(windows) {
        paths.extend([
            (spelled(r".GIT\hooks\pre-commit"), GIT_REFUSAL),
            (spelled(r".git.\hooks\pre-commit"), GIT_REFUSAL),
            (spelled(r".git::$INDEX_ALLOCATION\config"), GIT_REFUSAL),
            (spelled(r"STORE\hooks\commit-msg"), GIT_REFUSAL),
            (spelled(r"Settings\settings.json"), SETTINGS_REFUSAL),
            (spelled(r".RT\sample.slnx\documents.backup.json"), SETTINGS_REFUSAL),
            (spelled(r".rt.\Sample.slnx\documents.backup.json"), SETTINGS_REFUSAL),
            (spelled(r"COMPUTER\Solution-Folder.Key"), SETTINGS_REFUSAL),
        ]);
    }

    for (path, refusal) in paths {
        // Act
        let outcome = run_as_an_agent(&shell, "file.open-file", &[("path", &path)]);

        // Assert
        assert!(is_refused(&outcome, refusal), "case: {path}, outcome: {outcome:?}");
        assert_eq!(shell.shell.state("shell.documents").get("documents"), Some(&json!([])), "case: {path}, nothing is open");
    }
}

/// Covers SOLSTATE-006 and FILECMD-044: the folder `.rt` of any solution is closed to agents, with the saves that are under way in it. A person can open them.
#[test]
fn answer_request_when_an_agent_names_a_file_in_the_folder_of_a_solution_should_refuse_to_open_it() {
    let mut names = vec![".rt/saves/Notes.txt", ".rt/saves/not-there-yet", ".rt", "library/.rt/saves/Notes.txt", "missing/../.rt/saves/Notes.txt"];
    if cfg!(windows) {
        names.extend([".RT/saves/Notes.txt", ".rt./saves/Notes.txt"]);
    }
    for name in names {
        // Arrange
        let shell = ClosedFolderShell::with_data_folder("store", |prepared| {
            prepared.write(".rt/saves/Notes.txt").and_then(|()| prepared.write("library/.rt/saves/Notes.txt"))
        })
        .expect("the workbench opens");
        let path = format!("{}/{name}", shell.shell.folder().display());

        // Act
        let outcome = run_as_an_agent(&shell, "file.open-file", &[("path", &path)]);

        // Assert
        assert!(is_refused(&outcome, "This did not run. AI agents can"), "case: {name}, outcome: {outcome:?}");
        assert_eq!(shell.shell.state("shell.documents").get("documents"), Some(&json!([])), "case: {name}, nothing is open");
        if name == ".rt/saves/Notes.txt" {
            assert_eq!(shell.open(name), CommandOutcome::Completed, "a person can open it");
        }
    }
}

/// Puts a message into the output and an entry into the Error List, both at the first line of the file `name`, and returns the arguments that name them.
///
/// # Errors
///
/// Returns the name that something else has already, or that the entry is not listed.
fn add_messages(shell: &ClosedFolderShell, name: &str) -> Result<String, &'static str> {
    let path = shell.path(name);
    let (output, source) =
        shell.shell.context.update(|app| Ok::<_, &'static str>((OutputService::register(app, "Example")?, ErrorListService::source(app, "Example")?)))?;
    output.append([OutputEntry {
        text: "broken".to_owned(),
        project_number: None,
        message: Some(OutputMessage { severity: Severity::Error, place: Some(FilePlace { path: path.clone(), line: 1, column: None }) }),
    }]);
    source.add(ErrorListEntry {
        severity: Severity::Error,
        code: None,
        description: "broken".to_owned(),
        project: None,
        place: Some(EntryPlace { path, start: Some(SourcePosition { line: 1, column: None }), end: None }),
        tool: None,
        help_address: None,
        explanation: None,
    });
    source.publish();
    shell.settle();
    shell.shell.state("error-list.entries").pointer("/entries/0/id").map(Value::to_string).ok_or("there is no entry")
}

/// Covers GITBASE-098, "for files, not only for paths in a command": a node, an entry and a line of the output open the file for a person, and not for an
/// agent.
#[test]
fn answer_request_when_an_agent_points_at_a_closed_file_should_not_open_it() {
    for (name, refusal) in CLOSED_FILES {
        // Arrange
        let shell = ClosedFolderShell::new().expect("the workbench opens");
        let entry = add_messages(&shell, name).expect("the messages are new");
        let node = shell.node(file_name(name)).expect("the file is in the solution");
        let ways: [(&'static str, Vec<(&str, &str)>); 4] = [
            ("solution-explorer.open", vec![("node", &node)]),
            ("solution-explorer.open", Vec::new()),
            ("error-list.open-entry", vec![("entry", &entry)]),
            ("output.go-to-message", vec![("line", "0")]),
        ];
        // Otherwise the person who selects the file has it open already.
        shell.shell.run("solution-explorer.preview-selected-items", &[]);

        for (id, pairs) in ways {
            shell.shell.run("solution-explorer.select-node", &[("node", &node)]);

            // Act
            let outcome = run_as_an_agent(&shell, id, &pairs);

            // Assert
            assert_eq!(shell.document(name), None, "case: {id} {pairs:?}, {name}, outcome: {outcome:?}");
            assert!(is_refused(&outcome, refusal), "case: {id} {pairs:?}, {name}, outcome: {outcome:?}");
            shell.shell.run(id, &pairs);
            assert!(shell.document(name).is_some(), "a person can open it: {id} {pairs:?}, {name}");
            shell.shell.run("window.close-document", &[]);
        }
    }
}

/// Covers GITBASE-098 for the project file of a project that a solution has in the folder `.git`.
#[test]
fn answer_request_when_an_agent_edits_a_closed_project_file_should_not_open_it() {
    // Arrange
    let shell = ClosedFolderShell::new().expect("the workbench opens");
    let node = shell.node(file_name(PROJECT)).expect("the project is in the solution");

    // Act
    let outcome = run_as_an_agent(&shell, "solution-explorer.edit-project-file", &[("node", &node)]);

    // Assert
    assert_eq!(shell.document(PROJECT), None, "outcome: {outcome:?}");
    assert!(is_refused(&outcome, GIT_REFUSAL), "outcome: {outcome:?}");
    shell.shell.run("solution-explorer.edit-project-file", &[("node", &node)]);
    assert!(shell.document(PROJECT).is_some(), "a person can open it");
}

/// Covers GITBASE-098 and what is started later for an agent: the dialog that an agent's command opens does not lend it the user's rights.
#[test]
fn answer_request_when_a_closed_file_is_chosen_in_an_agents_dialog_should_not_open_it() {
    // Arrange
    let shell = ClosedFolderShell::new().expect("the workbench opens");
    let chosen = shell.path(HOOK);

    for (is_agent, is_opened) in [(true, false), (false, true)] {
        // Act
        if is_agent {
            run_as_an_agent(&shell, "file.open-file", &[]);
        } else {
            shell.shell.run("file.open-file", &[]);
        }
        let was_asked = shell.shell.context.did_prompt_for_paths();
        if was_asked {
            let path = chosen.clone();
            shell.shell.context.simulate_path_prompt_response(move |_| Some(vec![path]));
            shell.settle();
        }

        // Assert
        assert_eq!(shell.document(HOOK).is_some(), is_opened, "an agent: {is_agent}, asked: {was_asked}");
    }
}

/// Covers GITBASE-098 for going back and forward: a document that the user closed does not come back, and one that is open can be gone to and read.
#[test]
fn answer_request_when_an_agent_goes_back_should_show_a_closed_file_only_while_the_user_has_it_open() {
    // Arrange
    let shell = ClosedFolderShell::new().expect("the workbench opens");
    shell.open(HOOK);
    shell.open(ORDINARY);

    // Act
    let while_open = run_as_an_agent(&shell, "view.navigate-backward", &[]);
    let active = shell.shell.state("shell.documents").get("active").cloned();
    shell.shell.run("window.close-document", &[]);
    for id in ["view.navigate-backward", "view.navigate-forward", "view.navigate-backward"] {
        run_as_an_agent(&shell, id, &[]);
    }

    // Assert
    assert!(matches!(while_open, RunOutcome::Completed { .. }), "outcome: {while_open:?}");
    assert_eq!(active, Some(json!(shell.argument(HOOK))));
    assert_eq!(shell.document(HOOK), None);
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

/// Opens the new file `name`, in which a person has changed something and undone a part of it, so that it can be saved, undone and redone, selects its first
/// word and copies it.
///
/// # Errors
///
/// Returns why the file could not be written.
fn open_for_every_command(shell: &ClosedFolderShell, name: &str) -> Result<(), Box<dyn Error>> {
    shell.write(name)?;
    shell.open(name);
    for text in ["one\n", "two\n"] {
        shell.shell.run("editor.set-selection", &[("anchor", "0")]);
        shell.shell.run("editor.insert-text", &[("text", text)]);
    }
    shell.shell.run("edit.undo", &[]);
    shell.shell.copy_to_clipboard("pasted");
    Ok(())
}

/// Runs every command for `origin`, also those that are added later, while a document in the folder `folder` is the active one, without naming it and, where
/// that is possible, naming it. Returns each run that changed the document or its file, and each that did not and does not say why, with its outcome. A
/// document that was changed is followed by a fresh one.
///
/// # Errors
///
/// Returns why a file could not be written.
fn run_every_command(shell: &ClosedFolderShell, folder: &str, origin: CommandOrigin) -> Result<Vec<(String, CommandOutcome)>, Box<dyn Error>> {
    let commands = shell.shell.context.read(|app| {
        let all = CommandDispatcher::commands(app).into_iter();
        all.filter(|command| CommandDispatcher::is_implemented(app, command.id)).collect::<Vec<_>>()
    });
    let mut changing = Vec::new();
    let mut file_count = 0;
    let mut name = format!("{folder}/file-{file_count}");
    open_for_every_command(shell, &name)?;
    for command in commands {
        for is_named in [false, true] {
            let is_path = |kind: ParameterKind| kind == ParameterKind::Path;
            if is_named && !command.parameters.iter().any(|parameter| is_path(parameter.kind)) {
                continue;
            }
            let given = command.parameters.iter().filter(|parameter| if is_path(parameter.kind) { is_named } else { parameter.is_required });
            let arguments = given.fold(CommandArguments::default(), |arguments, parameter| {
                let value = if is_path(parameter.kind) { shell.argument(&name) } else { sample_value(parameter.name).to_owned() };
                arguments.with(parameter.name, value)
            });
            shell.shell.run("window.activate-document", &[("path", &shell.argument(&name))]);
            shell.shell.run("editor.set-selection", &[("anchor", "0"), ("head", "5")]);
            let before = shell.content(&name);
            let outcome = shell.run_for(origin, command.id.as_str(), &arguments);
            if let Some(cancelling) = answering(&outcome, "cancel") {
                shell.run_for(CommandOrigin::User, "window.answer-question", &cancelling);
            }
            if shell.content(&name) != before {
                changing.push((format!("{}{}", command.id, if is_named { " with the path" } else { "" }), outcome));
                // The old document would make every later command slower.
                let closing = shell.shell.run("window.close-document", &[("path", &shell.argument(&name))]);
                if let Some(discarding) = answering(&closing, "dont-save") {
                    shell.run_for(CommandOrigin::User, "window.answer-question", &discarding);
                }
                file_count += 1;
                name = format!("{folder}/file-{file_count}");
                open_for_every_command(shell, &name)?;
            }
        }
    }
    Ok(changing)
}

/// Covers GITBASE-098 for every command there is, with or without a path, so that one that is added later is covered too: what an agent runs does not edit,
/// undo in or save a document that the user opened from Git's own data folder. Each closed folder has a test of its own, because running every command takes
/// minutes. [`run_when_a_person_runs_any_command_should_change_a_closed_document`] shows that the commands have something to do there.
#[test]
fn run_when_an_agent_runs_any_command_should_leave_a_closed_document_alone() {
    // Arrange
    let shell = ClosedFolderShell::new().expect("the workbench opens");

    // Act
    let changing = run_every_command(&shell, ".git/hooks", AGENT).expect("the files can be written");

    // Assert
    let commands: Vec<&str> = changing.iter().map(|(command, _)| command.as_str()).collect();
    assert_eq!(commands, Vec::<&str>::new());
}

/// Covers SOLSTATE-006 as [`run_when_an_agent_runs_any_command_should_leave_a_closed_document_alone`] does GITBASE-098: the document is from the folder in
/// which Rustide remembers things about the solution.
#[test]
fn run_when_an_agent_runs_any_command_should_leave_a_remembered_document_alone() {
    // Arrange
    let shell = ClosedFolderShell::new().expect("the workbench opens");

    // Act
    let changing = run_every_command(&shell, ".rt/Sample.slnx", AGENT).expect("the files can be written");

    // Assert
    let commands: Vec<&str> = changing.iter().map(|(command, _)| command.as_str()).collect();
    assert_eq!(commands, Vec::<&str>::new());
}

/// Covers MCPOPTIONS-054 and SOLSTATE-006 as [`run_when_an_agent_runs_any_command_should_leave_a_closed_document_alone`] does GITBASE-098: the document is from
/// the folder of the key.
#[test]
fn run_when_an_agent_runs_any_command_should_leave_a_document_beside_the_key_alone() {
    // Arrange
    let shell = ClosedFolderShell::new().expect("the workbench opens");

    // Act
    let changing = run_every_command(&shell, "computer", AGENT).expect("the files can be written");

    // Assert
    let commands: Vec<&str> = changing.iter().map(|(command, _)| command.as_str()).collect();
    assert_eq!(commands, Vec::<&str>::new());
}

/// Covers GITBASE-098, "People are not affected": the same commands change and save the document for a person.
#[test]
fn run_when_a_person_runs_any_command_should_change_a_closed_document() {
    // Arrange
    let shell = ClosedFolderShell::new().expect("the workbench opens");

    // Act
    let changing = run_every_command(&shell, ".git/hooks", CommandOrigin::User).expect("the files can be written");

    // Assert
    let commands: Vec<&str> = changing.iter().map(|(command, _)| command.as_str()).collect();
    for command in [
        "build.build-solution",
        "edit.cut",
        "edit.delete",
        "edit.paste",
        "edit.redo",
        "edit.redo-steps with the path",
        "edit.undo",
        "edit.undo with the path",
        "editor.insert-text",
        "editor.insert-text with the path",
        "editor.new-line",
        "file.save",
        "file.save-all",
    ] {
        assert!(commands.contains(&command), "{command} had nothing to do: {commands:?}");
    }
}

/// Covers GITBASE-098 and MCPOPTIONS-054: the document can be read, and whoever wants to change it is told why that is not possible.
#[test]
fn answer_request_when_an_agent_changes_a_closed_document_should_say_why_not() {
    for (name, refusal) in ALL_CLOSED_FILES {
        // Arrange
        let shell = ClosedFolderShell::new().expect("the workbench opens");
        shell.open_and_change(name, "by the user ");
        shell.shell.copy_to_clipboard("by an agent ");
        let before = shell.content(name);

        for (id, pairs) in [
            ("editor.insert-text", vec![("text", "by an agent ")]),
            ("editor.delete-word-forward", Vec::new()),
            ("edit.undo", Vec::new()),
            ("edit.undo-steps", vec![("count", "1")]),
            ("file.save", Vec::new()),
        ] {
            // Act
            let outcome = run_as_an_agent(&shell, id, &pairs);

            // Assert
            assert!(is_refused(&outcome, refusal), "case: {id}, {name}, outcome: {outcome:?}");
            assert_eq!(shell.content(name), before, "case: {id}, {name}");
        }
        // Pasting needs Read the Clipboard (MCPOPTIONS-060), so this agent has the permission: it does not open the folder.
        let pasting = shell.run_for(AGENT, "edit.paste", &CommandArguments::default());
        assert!(matches!(&pasting, CommandOutcome::Failed { message } if message.contains(refusal)), "case: edit.paste, {name}, outcome: {pasting:?}");
        assert_eq!(shell.content(name), before, "case: edit.paste, {name}");
        assert_eq!(before.text, Some(format!("by the user {TEXT}")), "it can be read");
        assert_eq!(before.is_dirty, Some(true));
    }
}

/// Covers GITBASE-098, "People are not affected", also right after an agent was refused: the user types, undoes, redoes and saves with the keyboard.
#[test]
fn simulate_keystrokes_when_a_person_works_in_a_closed_document_should_change_and_save_it() {
    for (name, _) in ALL_CLOSED_FILES {
        // Arrange
        let mut shell = ClosedFolderShell::new().expect("the workbench opens");
        shell.open(name);
        run_as_an_agent(&shell, "editor.insert-text", &[("text", "by an agent ")]);
        run_as_an_agent(&shell, "file.save", &[]);

        // Act
        shell.shell.press("x y");
        let typed = shell.content(name).text;
        shell.shell.press("ctrl-z");
        let undone = shell.content(name).text;
        shell.shell.press("ctrl-y");
        shell.shell.press("ctrl-s");
        shell.settle();

        // Assert
        let expected = format!("xy{TEXT}");
        assert_eq!(typed.as_deref(), Some(expected.as_str()), "case: {name}");
        assert_ne!(undone, typed, "case: {name}");
        assert_eq!(shell.content(name).on_disk, Some(expected), "case: {name}");
    }
}

/// Covers GITBASE-098 and MCPOPTIONS-054 for Save All and for a build that saves first: they save the other documents, and the result names the one that they
/// left out. Neither the order of the tabs nor which document is active makes a difference.
#[test]
fn run_when_an_agent_saves_everything_should_leave_closed_documents_out_and_name_them() {
    for (name, _) in ALL_CLOSED_FILES {
        for command in ["file.save-all", "build.build-solution"] {
            for is_closed_one_first in [true, false] {
                // Arrange
                let shell = ClosedFolderShell::new().expect("the workbench opens");
                let order = if is_closed_one_first { [name, ORDINARY] } else { [ORDINARY, name] };
                for changed in order {
                    shell.open_and_change(changed, "changed ");
                }
                let before = shell.content(name);

                // Act
                let outcome = shell.run_for(AGENT, command, &CommandArguments::default());

                // Assert
                let case = format!("{command}, {order:?}");
                assert_eq!(shell.content(name), before, "case: {case}");
                assert_eq!(shell.content(ORDINARY).on_disk, Some(format!("changed {TEXT}")), "case: {case}");
                let said = format!("{} {}", told_by(&outcome), shell.shown());
                assert!(said.contains(file_name(name)), "case: {case}, said: {said}");
                shell.shell.run("file.save-all", &[]);
                assert_eq!(shell.content(name).on_disk, Some(format!("changed {TEXT}")), "a person can save it: {case}");
            }
        }
    }
}

/// Covers GITBASE-098 for the answer Save before Rustide exits, whoever asked to exit and whoever answers: when one of them is an agent, nothing is done at
/// all, because the unsaved changes of the closed document would be lost by going on.
#[test]
fn answer_question_when_an_agent_takes_part_in_exiting_should_do_nothing_while_a_closed_document_is_unsaved() {
    for (asking, answering_one) in [(AGENT, AGENT), (AGENT, CommandOrigin::User), (CommandOrigin::User, AGENT), (CommandOrigin::User, CommandOrigin::User)] {
        // Arrange
        let shell = ClosedFolderShell::new().expect("the workbench opens");
        // Files are written in the order of the tabs, and the document opened last has the first one: were anything written, the ordinary one would be.
        for name in [HOOK, ORDINARY] {
            shell.open_and_change(name, "changed ");
        }
        let before = [ORDINARY, HOOK].map(|name| shell.content(name));

        // Act
        let asked = shell.run_for(asking, "file.exit", &CommandArguments::default());
        let answered = answering(&asked, "save").map(|arguments| shell.run_for(answering_one, "window.answer-question", &arguments));

        // Assert
        let case = format!("{asking:?} asks, {answering_one:?} answers: {asked:?}, {answered:?}");
        if asking == CommandOrigin::User && answering_one == CommandOrigin::User {
            assert_eq!([ORDINARY, HOOK].map(|name| shell.content(name).on_disk), [(); 2].map(|()| Some(format!("changed {TEXT}"))), "{case}");
            continue;
        }
        assert_eq!([ORDINARY, HOOK].map(|name| shell.content(name)), before, "{case}");
        let said = format!("{} {:?} {}", told_by(&asked), answered.as_ref().map(told_by), shell.shown());
        assert!(said.contains(file_name(HOOK)), "{case}, said: {said}");
    }
}

/// Covers GITBASE-098 for what goes on after the answer: the user changes the closed document while the files are written, so Rustide looks again
/// (QUESTION-023), and an agent still cannot have it saved.
#[test]
fn answer_question_when_a_closed_document_is_changed_while_files_are_written_should_not_save_it_for_an_agent() {
    for asking in [AGENT, CommandOrigin::User] {
        // Arrange
        let shell = ClosedFolderShell::new().expect("the workbench opens");
        shell.open(HOOK);
        shell.open_and_change(ORDINARY, "changed ");
        let asked = shell.run_for(asking, "file.exit", &CommandArguments::default());
        let saving = answering(&asked, "save").expect("only the ordinary document is unsaved, so the question comes");

        // Act
        shell.start_for(AGENT, "window.answer-question", &saving);
        let typing = CommandArguments::default().with("path", shell.argument(HOOK)).with("text", "changed ");
        shell.start_for(CommandOrigin::User, "editor.insert-text", &typing);
        shell.settle();
        let number = shell.shell.state("shell.question").get("id").cloned().unwrap_or_default();
        let saving_again = CommandArguments::default().with("question", number.to_string()).with("answer", "save");
        let answered_again = shell.run_for(AGENT, "window.answer-question", &saving_again);

        // Assert
        let case = format!("{asking:?} asks, question {number} was answered too: {answered_again:?}");
        assert_eq!(shell.content(ORDINARY).on_disk, Some(format!("changed {TEXT}")), "{case}");
        let hook = shell.content(HOOK);
        assert_eq!((hook.text, hook.is_dirty, hook.on_disk), (Some(format!("changed {TEXT}")), Some(true), Some(TEXT.to_owned())), "{case}");
    }
}

/// Covers GITBASE-098 for the answer Save before a document closes, over the agent's own connection, which needs no permission for that.
#[test]
fn answer_question_when_an_agent_takes_part_in_closing_should_leave_a_closed_document_open_and_unsaved() {
    for (name, _) in ALL_CLOSED_FILES {
        for is_agent_asking in [true, false] {
            // Arrange
            let shell = ClosedFolderShell::new().expect("the workbench opens");
            shell.open_and_change(name, "changed ");
            let before = shell.content(name);

            // Act
            let asking: Box<dyn Debug> = if is_agent_asking {
                Box::new(run_as_an_agent(&shell, "window.close-document", &[]))
            } else {
                Box::new(shell.shell.run("window.close-document", &[]))
            };
            let number = shell.shell.state("shell.question").get("id").cloned().unwrap_or_default();
            let answered = run_as_an_agent(&shell, "window.answer-question", &[("question", &number.to_string()), ("answer", "save")]);

            // Assert
            assert_eq!(shell.content(name), before, "{name}, an agent asks: {is_agent_asking}, {asking:?}, {answered:?}");
        }
    }
}

/// Covers GITBASE-098, "Under another name": `.git` is a link here, and Git names the link and not where it leads. On Windows the link is a junction.
#[test]
fn answer_request_when_the_data_folder_is_behind_a_link_should_close_the_folder_itself() {
    // Arrange
    let shell = ClosedFolderShell::with_data_folder("library/.git", |shell| {
        fs::create_dir_all(shell.path("library"))?;
        Ok(link_folder(&shell.path("store"), &shell.path("library/.git"))?)
    })
    .expect("the workbench opens");
    let node = shell.node(file_name(STORED_HOOK)).expect("the file is in the solution");

    // Act
    let by_path = run_as_an_agent(&shell, "file.open-file", &[("path", &shell.argument(STORED_HOOK))]);
    let by_node = run_as_an_agent(&shell, "solution-explorer.open", &[("node", &node)]);

    // Assert
    assert!(is_refused(&by_path, GIT_REFUSAL), "outcome: {by_path:?}");
    assert!(is_refused(&by_node, GIT_REFUSAL), "outcome: {by_node:?}");
    assert_eq!(shell.document(STORED_HOOK), None);
}

/// Covers GITBASE-098 for a folder that an agent used before the repository was read: what it has open from there can no longer be changed or saved by it.
#[test]
fn answer_request_when_the_repository_is_read_meanwhile_should_not_change_what_an_agent_opened_before() {
    // Arrange
    let mut opened = None;
    let shell = ClosedFolderShell::with_data_folder("store", |shell| {
        run_as_an_agent(shell, "file.open-file", &[("path", &shell.argument(STORED_HOOK))]);
        run_as_an_agent(shell, "editor.insert-text", &[("text", "by an agent ")]);
        opened = Some(shell.content(STORED_HOOK));
        Ok(())
    })
    .expect("the workbench opens");

    // Act
    let outcomes = [("editor.insert-text", vec![("text", "again ")]), ("file.save", Vec::new())].map(|(id, pairs)| run_as_an_agent(&shell, id, &pairs));

    // Assert
    assert_eq!(Some(shell.content(STORED_HOOK)), opened, "outcomes: {outcomes:?}");
    assert_eq!(shell.content(STORED_HOOK).on_disk.as_deref(), Some(TEXT), "outcomes: {outcomes:?}");
}

/// Covers GITBASE-098 and MCPOPTIONS-054 for a link with an ordinary name, which only the disk can tell. An agent may be refused at once or when the file was
/// looked at, but it neither gets to see the text nor changes the file, also when the user has opened it through the link.
#[test]
fn answer_request_when_a_link_leads_to_a_closed_folder_should_not_show_or_change_what_is_there() {
    for (target, file) in [
        (".git/hooks", "pre-commit"),
        ("store/hooks", "commit-msg"),
        ("settings", "settings.backup.json"),
        ("computer", "solution-folder.key"),
        (".rt/Sample.slnx", "documents.backup.json"),
    ] {
        // Arrange
        let shell = ClosedFolderShell::new().expect("the workbench opens");
        link_folder(&shell.path(target), &shell.path("link")).expect("the folder can be linked");
        let linked = format!("link/{file}");

        // Act
        let opening = run_as_an_agent(&shell, "file.open-file", &[("path", &shell.argument(&linked))]);
        let shown = shell.shell.state("shell.documents").to_string();
        let opened_by_the_user = shell.open(&linked);
        let outcome = run_as_an_agent(&shell, "editor.insert-text", &[("text", "by an agent ")]);
        let after_editing = shell.content(&linked).text;
        shell.shell.run("editor.insert-text", &[("text", "by the user ")]);
        let saves = ["file.save", "file.save-all", "build.build-solution"].map(|id| shell.run_for(AGENT, id, &CommandArguments::default()));
        let after_saving = shell.content(&linked);

        // Assert
        assert!(!shown.contains("gamma"), "case: {target}, outcome: {opening:?}, shown: {shown}");
        assert_eq!(opened_by_the_user, CommandOutcome::Completed);
        assert_eq!(after_editing.as_deref(), Some(TEXT), "case: {target}, outcome: {outcome:?}");
        assert_eq!((after_saving.is_dirty, after_saving.on_disk.as_deref()), (Some(true), Some(TEXT)), "case: {target}, outcomes: {saves:?}");
    }
}

/// Covers the other side of GITBASE-098: files with names that only look like it, and everything else in the solution's folder, are an agent's to change.
#[test]
fn answer_request_when_an_agent_works_with_ordinary_files_should_let_it() {
    // Arrange
    let shell = ClosedFolderShell::new().expect("the workbench opens");

    for name in [
        ORDINARY,
        ".gitignore",
        ".gitattributes",
        ".github/build.yml",
        "git/config",
        "my.git/config",
        "stores/a.txt",
        "settings.json",
        ".rtf/a.txt",
        "rt/a.txt",
        "computers/solution-folder.key",
    ] {
        shell.write(name).expect("the file can be written");

        // Act
        let outcomes = [
            run_as_an_agent(&shell, "file.open-file", &[("path", &shell.argument(name))]),
            run_as_an_agent(&shell, "editor.insert-text", &[("text", "wrong ")]),
            run_as_an_agent(&shell, "edit.undo", &[]),
            run_as_an_agent(&shell, "editor.insert-text", &[("text", "changed ")]),
        ];
        let saved = run_as_an_agent(&shell, "file.save", &[]);

        // Assert
        assert!(outcomes.iter().all(|outcome| matches!(outcome, RunOutcome::Completed { .. })), "case: {name}, outcomes: {outcomes:?}");
        assert!(matches!(saved, RunOutcome::Started { .. }), "case: {name}, saved: {saved:?} (FILECMD-045)");
        assert_eq!(shell.content(name).on_disk, Some(format!("changed {TEXT}")), "case: {name}");
    }
}

/// Covers FILECMD-052 with GITBASE-098: Save As lets an agent write a new file where it may write, and refuses a file that is closed to it, one outside its
/// folders, and one that is there.
#[test]
fn answer_request_when_an_agent_saves_a_document_to_another_file_should_write_only_where_it_may() {
    for (name, is_written) in [("copies.txt", true), ("there.txt", false), (".git/hooks/post-merge", false), ("../outside.txt", false)] {
        // Arrange
        let shell = ClosedFolderShell::new().expect("the workbench opens");
        for file in [ORDINARY, "there.txt"] {
            shell.write(file).expect("the file can be written");
        }
        // It has to be on until the file is written.
        shell.shell.context.update(|app| switch_mcp(app, true));
        run_as_an_agent(&shell, "file.open-file", &[("path", &shell.argument(ORDINARY))]);
        run_as_an_agent(&shell, "editor.insert-text", &[("text", "changed ")]);
        let before = fs::read_to_string(shell.path(name)).ok();

        // Act
        let outcome = run_as_an_agent(&shell, "file.save-as", &[("path", &shell.argument(name))]);
        shell.settle();

        // Assert
        let expected = if is_written { Some(format!("changed {TEXT}")) } else { before };
        assert_eq!(fs::read_to_string(shell.path(name)).ok(), expected, "case: {name}, outcome: {outcome:?}");
        assert_eq!(shell.document(ORDINARY).is_some(), !is_written, "case: {name}, outcome: {outcome:?}");
        assert!(!shell.shell.context.did_prompt_for_new_path(), "case: {name}");
    }
}
/// The text of the document that the tests of Peek Definition peek from: a use of a name at byte 12. It shares no word with [`TEXT`].
const PEEKING: &str = "class Use { Target target; }\n";

/// A file in the folder `.rt` of the solution, which is closed to agents for reading too (MCPOPTIONS-054).
const SAVED: &str = ".rt/saves/Notes.txt";

/// Returns the workbench of [`ClosedFolderShell::new`] with the file [`SAVED`], and with `Peeking.cs` of the solution's folder open as a person opens it, the
/// caret in a name whose definition a language service finds at the first line of the file `name`.
///
/// # Errors
///
/// Returns why the workbench could not be set up or a file could not be written.
fn peeking_shell(name: &str) -> Result<ClosedFolderShell, Box<dyn Error>> {
    let shell = ClosedFolderShell::with_data_folder("store", |prepared| prepared.write(SAVED))?;
    let service = Arc::new(FakeLanguageService::default());
    use_language_service(&shell.shell, &service);
    shell.shell.open("Peeking.cs", PEEKING)?;
    shell.shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    let place = SymbolLocation { path: shell.path(name), start_line: 1, start_column: 1, end_line: 1, end_column: 6, code: Vec::new() };
    service.set_symbol_locations(SymbolRelation::Definition, vec![place]);
    Ok(shell)
}

/// Covers GITBASE-098, "for files, not only for paths in a command", and MCPOPTIONS-054 for the folder `.rt`, which is closed for reading too: a definition
/// that the language service finds in such a file is one more way to name it. Peek Definition shows an agent no text of the file; a person sees it.
#[test]
fn answer_request_when_an_agent_peeks_at_a_definition_in_a_closed_file_should_show_no_text_of_it() {
    for name in [HOOK, STORED_HOOK, SAVED] {
        // Arrange
        let shell = peeking_shell(name).expect("the workbench opens");

        // Act
        let outcome = run_as_an_agent(&shell, "edit.peek-definition", &[]);

        // Assert
        let shown = shell.shell.state("shell.documents").to_string();
        assert!(shown.contains("class Use"), "case: {name}: the state shows the document that was peeked from");
        assert!(!shown.contains("gamma") && !shown.contains("alpha beta"), "case: {name}, outcome: {outcome:?}, shown: {shown}");
        shell.shell.run("edit.peek-definition", &[("path", &shell.argument("Peeking.cs"))]);
        shell.settle();
        assert!(shell.shell.state("shell.documents").to_string().contains("gamma"), "a person sees it: {name}");
    }
}

/// Covers PEEK-011, GITBASE-098 and MCPOPTIONS-054: the file of a promoted peek view opens on behalf of whoever runs the command, so an agent that promotes
/// the peek view of a person on a closed file is refused; no document opens and the peek view stays as it is.
#[test]
fn answer_request_when_an_agent_promotes_a_peek_view_on_a_closed_file_should_refuse_to_open_it() {
    for (name, refusal) in CLOSED_FILES.into_iter().chain([(SAVED, "This did not run. AI agents can")]) {
        // Arrange
        let shell = peeking_shell(name).expect("the workbench opens");
        shell.shell.run("edit.peek-definition", &[]);
        shell.settle();
        let view = shell.shell.editor().get("peekDefinition").cloned();

        // Act
        let outcome = run_as_an_agent(&shell, "editor.peek-promote", &[]);

        // Assert
        assert!(view.as_ref().is_some_and(Value::is_object), "case: {name}: the person has a peek view");
        assert!(is_refused(&outcome, refusal), "case: {name}, outcome: {outcome:?}");
        assert_eq!(shell.document(name), None, "case: {name}: no document opened");
        assert_eq!(shell.shell.editor().get("peekDefinition").cloned(), view, "case: {name}: PEEK-011: the peek view stays as it is");
    }
}

/// Covers ERRORLIST-004, ERRORLIST-029 and ERRORLIST-064 with MCPOPTIONS-054: the details of an entry about a closed file can hold words of it, as can every
/// line of its description. An agent cannot show the details, is not told whether there are any, and reads neither while a person sees both.
#[test]
fn answer_request_when_an_entry_about_a_closed_file_has_details_should_not_tell_an_agent_what_they_say() {
    for (name, is_told) in [(HOOK, false), (SETTINGS, false), (ORDINARY, true)] {
        // Arrange
        let shell = ClosedFolderShell::new().expect("the workbench opens");
        shell.shell.run("view.error-list", &[]);
        let source = shell.shell.context.update(|app| ErrorListService::source(app, "Example")).expect("no feature has this source");
        source.add(ErrorListEntry {
            severity: Severity::Error,
            code: None,
            description: "alpha\ngamma".to_owned(),
            project: None,
            place: Some(EntryPlace { path: shell.path(name), start: Some(SourcePosition { line: 1, column: None }), end: None }),
            tool: None,
            help_address: None,
            explanation: Some("beta".to_owned()),
        });
        source.publish();
        shell.settle();
        let id = shell.shell.state("error-list.entries").pointer("/entries/0/id").map(Value::to_string).unwrap_or_default();
        let read_by_agent = |state: &str| {
            let request = AutomationRequest::ReadState { state: state.to_owned(), start: None, count: None };
            let response = shell.shell.context.update(|app| CommandDispatcher::run_for(app, AGENT, |agent_app| answer_request(request, agent_app)));
            format!("{response:?}")
        };

        // Act
        let outcome = run_as_an_agent(&shell, "error-list.toggle-details", &[("entry", &id)]);
        shell.settle();
        if !is_told {
            shell.shell.run("error-list.toggle-details", &[("entry", &id)]);
            shell.settle();
        }
        let (entries, window) = (read_by_agent("error-list.entries"), read_by_agent("error-list.window"));

        // Assert
        assert_eq!(matches!(outcome, RunOutcome::Completed { .. }), is_told, "{name}: {outcome:?}");
        let shown = shell.shell.state("error-list.window").to_string();
        assert!(shown.contains(r#""details":"beta""#), "{name}: a person sees the details: {shown}");
        assert!(shown.contains(r#""description":"gamma""#), "{name}: a person sees the further line: {shown}");
        assert_eq!((entries.contains("isShowingDetails"), window.contains("beta")), (is_told, is_told), "{name}: {entries}\n{window}");
        assert_eq!((entries.contains("gamma"), window.contains("gamma")), (is_told, is_told), "{name}: {entries}\n{window}");
        assert!(is_told || !entries.contains("beta"), "{name}: {entries}");
    }
}

/// Covers DIAG-050 with MCPOPTIONS-054: what is found while a person types in a closed file can hold words of it. An agent reads that there is an entry, but
/// not what it says, neither among the entries nor in the window, and all of it about an ordinary file.
#[test]
fn answer_request_when_errors_are_found_in_a_closed_document_should_not_tell_an_agent_what_they_say() {
    for (name, is_told) in [(HOOK, false), (SETTINGS, false), (KEY, false), (REMEMBERED, false), (ORDINARY, true)] {
        // Arrange
        let shell = ClosedFolderShell::new().expect("the workbench opens");
        shell.open(name);
        shell.shell.run("view.error-list", &[]);
        let message = "The name 'alpha' does not exist.";
        let wrong = Diagnostic {
            range: ByteOffset::new(0)..ByteOffset::new(5),
            severity: DiagnosticSeverity::Error,
            id: "CS0103".into(),
            message: message.into(),
            help_address: None,
        };
        let found = Arc::new(DocumentDiagnostics { diagnostics: vec![wrong], omitted_count: 0, is_syntax_only: false });
        let snapshot = TextSnapshot::new(TEXT, TextVersion::default());
        shell.shell.context.update(|app| ErrorListService::report_document(app, &shell.path(name), snapshot, found));
        shell.settle();
        shell.settle();

        for state in ["error-list.entries", "error-list.window", "shell.documents"] {
            // Act
            let request = AutomationRequest::ReadState { state: state.to_owned(), start: None, count: None };
            let response = shell.shell.context.update(|app| CommandDispatcher::run_for(app, AGENT, |agent_app| answer_request(request, agent_app)));

            // Assert
            let told = format!("{response:?}");
            let has_entry = state == "shell.documents" || told.contains("CS0103");
            assert!(has_entry, "{name}, {state}: the entry is not there: {told}");
            assert_eq!(told.contains("alpha"), is_told, "{name}, {state}: {told}");
        }
    }
}
