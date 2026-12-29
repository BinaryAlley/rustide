//! [`ActionShell`]: the desktop app with an agent, a file that offers quick actions and files that no agent may use, for the limits of agents in
//! specs/editor/quick-actions.md (QUICKACT-018 and QUICKACT-030).

use std::{
    error::Error,
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome};
use rustide_commands::CommandOutcome;
use rustide_language::{
    ChangedFile, ChangedPlace, ChangedText, DocumentDiagnostics, QuickAction, QuickActionChanges, QuickActionId, QuickActionKind, Utf16Place,
    fixtures::FakeLanguageService,
};
use rustide_testkit::link_folder;
use rustide_text::TextVersion;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    edit_shell::{told_by, wait_for_the_end_of_the_language_host},
    editor_context_menu::register_language_service,
    mcp_shell::{Agent, McpShell, settings_with, text},
};

/// The command that applies an action.
pub(crate) const APPLY: &str = "edit.apply-quick-action";

/// The state with the operations of agents.
pub(crate) const OPERATIONS: &str = "editor.agent-commands";

/// The text of the file whose actions are read.
pub(crate) const CART: &str = "class Cart { }\n";

/// The text of the file beside it, which is not open.
pub(crate) const SHELF: &str = "class Shelf5524 { }\n";

/// The SHA-256 of [`SHELF`].
const HASH_OF_SHELF: &str = "d3516ff72da20adc5726d288424d9539d4b6bc06badb1c7cde42eb7ed6c65b92";

/// The text of each file that no agent may use. No commit id, time or temporary folder has a word like those in it.
pub(crate) const VAULT: &str = "class Vault7391 { int cellar7391; }\n";

/// The SHA-256 of [`VAULT`].
const HASH_OF_VAULT: &str = "4d9029b6288c949f71b7d067389933990acc6d9d1f59b78e3ca0653b8efb806c";

/// The name of the files with [`VAULT`].
const VAULT_NAME: &str = "Vault7391.cs";

/// The line that the changes of these tests put at the start of a file.
pub(crate) const ADDED: &str = "// New.\n";

/// What only the files that no agent may use have in their names, their folders or their texts, in lowercase.
const PRIVATE_WORDS: [&str; 3] = ["vault7391", "cellar7391", "strongroom7391"];

/// A way to name a file that no agent of these tests may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    /// A file outside the solution's folder, by its own path.
    Outside,
    /// The file outside, out of the solution's folder through its parents.
    ThroughTheParentFolders,
    /// The file outside, through a link in the solution's folder.
    ThroughALink,
    /// The file outside, in capital letters.
    InCapitals,
    /// The file outside, with slashes only.
    WithSlashes,
    /// The file outside, with the prefix that Windows has for long paths.
    WithTheLongPrefix,
    /// A file in a folder whose name begins like that of the solution's folder.
    InASimilarFolder,
    /// A file in Git's own folder inside the solution's.
    InGitsFolder,
    /// The file in Git's folder, whose name is in capital letters.
    InGitsFolderInCapitals,
    /// The file in Git's folder, whose name has a dot at its end, which Windows leaves out.
    InGitsFolderWithADot,
    /// The file in Git's folder, through a link of an ordinary name.
    InGitsFolderThroughALink,
    /// A file in the folder that Rustide has beside a solution.
    InRustidesFolder,
    /// A file in the folder of Rustide's settings.
    InTheSettingsFolder,
    /// The file in the folder of the settings, through a link in the solution's folder.
    InTheSettingsFolderThroughALink,
}

/// Every [`Way`].
pub(crate) const WAYS: [Way; 14] = [
    Way::Outside,
    Way::ThroughTheParentFolders,
    Way::ThroughALink,
    Way::InCapitals,
    Way::WithSlashes,
    Way::WithTheLongPrefix,
    Way::InASimilarFolder,
    Way::InGitsFolder,
    Way::InGitsFolderInCapitals,
    Way::InGitsFolderWithADot,
    Way::InGitsFolderThroughALink,
    Way::InRustidesFolder,
    Way::InTheSettingsFolder,
    Way::InTheSettingsFolderThroughALink,
];

/// What there is to change: the open documents and the files on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Standing {
    /// The path and the text of each open document, and whether it has unsaved changes.
    pub(crate) documents: Vec<(PathBuf, String, bool)>,
    /// The path and the text of each code file, in the order of the paths.
    pub(crate) on_disk: Vec<(PathBuf, String)>,
}

impl Standing {
    /// Returns the text of the open document called `name` and whether it has unsaved changes, or `None` when it is not open.
    pub(crate) fn document(&self, name: &str) -> Option<(&str, bool)> {
        let found = self.documents.iter().find(|(path, ..)| path.file_name().is_some_and(|own| own.eq_ignore_ascii_case(name)));
        found.map(|(_, shown, is_dirty)| (shown.as_str(), *is_dirty))
    }
}

/// The app in which a person has `Cart.cs` of the solution's folder open, whose quick actions are known, and an agent that may use that folder only.
pub(crate) struct ActionShell {
    /// The app.
    pub(crate) shell: McpShell,
    /// The agent.
    pub(crate) agent: Agent,
    /// The language service, which answers when the test says so.
    pub(crate) service: Arc<FakeLanguageService>,
    /// Holds the folder outside; removed when the shell is dropped.
    outside: TempDir,
}

impl ActionShell {
    /// Starts the app, writes the files, and opens `Cart.cs`.
    ///
    /// # Errors
    ///
    /// Returns why the app could not be started, a file not be written or the agent not be attached.
    pub(crate) fn new() -> Result<Self, Box<dyn Error>> {
        Self::with(&[], actions(), DocumentDiagnostics::default())
    }

    /// Starts the app as [`Self::new`] does, where agents have the permissions `permissions`, and `offered` and `found` are what is offered and wrong in each
    /// file.
    ///
    /// # Errors
    ///
    /// Returns why the app could not be started, a file not be written or the agent not be attached.
    pub(crate) fn with(permissions: &[&str], offered: Vec<QuickAction>, found: DocumentDiagnostics) -> Result<Self, Box<dyn Error>> {
        let shell = McpShell::new(&settings_with(permissions))?;
        let outside = tempfile::tempdir()?;
        fs::create_dir_all(outside.path().join("Strongroom7391"))?;
        shell.open_solution()?;
        // Whenever a language host stops, the actions that are known go (QUICKACT-026).
        wait_for_the_end_of_the_language_host(&shell.context, &shell.home.file(""))?;
        let service = Arc::new(FakeLanguageService::default());
        service.offer_quick_actions(offered);
        service.report_diagnostics(found);
        register_language_service(&shell.context, &service);
        let agent = shell.attach()?;
        let created = Self { shell, agent, service, outside };
        for folder in [created.solution_folder().join(".git"), created.solution_folder().join(".rt"), created.similar_folder()] {
            fs::create_dir_all(folder)?;
        }
        for way in [Way::Outside, Way::InASimilarFolder, Way::InGitsFolder, Way::InRustidesFolder, Way::InTheSettingsFolder] {
            fs::write(created.vault(way)?, VAULT)?;
        }
        fs::write(created.shelf(), SHELF)?;
        fs::write(created.cart(), CART)?;
        created.open_as_a_person(&created.cart())?;
        Ok(created)
    }

    /// Returns the solution's folder.
    pub(crate) fn solution_folder(&self) -> PathBuf {
        self.shell.home.file("Cart.cs").with_file_name("")
    }

    /// Returns the path of `Cart.cs`, whose actions are read.
    pub(crate) fn cart(&self) -> PathBuf {
        self.shell.home.file("Cart.cs")
    }

    /// Returns the path of the file beside it, which the agent may use too.
    pub(crate) fn shelf(&self) -> PathBuf {
        self.shell.home.file("Shelf5524.cs")
    }

    /// Returns the folder whose name begins like that of the solution's folder.
    fn similar_folder(&self) -> PathBuf {
        self.shell.home.file("").with_file_name("files-strongroom7391")
    }

    /// Returns the folder outside.
    pub(crate) fn outside_folder(&self) -> PathBuf {
        self.outside.path().join("Strongroom7391")
    }

    /// Returns the path that leads to a file with [`VAULT`] on the way `way`, and makes the link that must be there for it.
    ///
    /// # Errors
    ///
    /// Returns that a folder has no name to go by, or why the link could not be made.
    pub(crate) fn vault(&self, way: Way) -> Result<PathBuf, Box<dyn Error>> {
        let solution = self.solution_folder();
        let outside = self.outside_folder().join(VAULT_NAME);
        let settings = self.shell.home.settings_file().with_file_name("");
        let through_a_link = |folder: &Path| -> io::Result<PathBuf> {
            let link = solution.join("passage");
            link_folder(folder, &link)?;
            Ok(link.join(VAULT_NAME))
        };
        Ok(match way {
            Way::Outside => outside,
            Way::ThroughTheParentFolders => {
                let name = self.outside.path().file_name().ok_or("the folder outside has no name")?;
                solution.join("..").join("..").join(name).join("Strongroom7391").join(VAULT_NAME)
            }
            Way::ThroughALink => through_a_link(&self.outside_folder())?,
            Way::InCapitals => PathBuf::from(outside.to_string_lossy().to_uppercase()),
            Way::WithSlashes => PathBuf::from(outside.to_string_lossy().replace('\\', "/")),
            Way::WithTheLongPrefix => PathBuf::from(format!(r"\\?\{}", outside.display())),
            Way::InASimilarFolder => self.similar_folder().join(VAULT_NAME),
            Way::InGitsFolder => solution.join(".git").join(VAULT_NAME),
            Way::InGitsFolderInCapitals => solution.join(".GIT").join(VAULT_NAME),
            Way::InGitsFolderWithADot => solution.join(".git.").join(VAULT_NAME),
            Way::InGitsFolderThroughALink => through_a_link(&solution.join(".git"))?,
            Way::InRustidesFolder => solution.join(".rt").join(VAULT_NAME),
            Way::InTheSettingsFolder => settings.join(VAULT_NAME),
            Way::InTheSettingsFolderThroughALink => through_a_link(&settings)?,
        })
    }

    /// Opens the file at `path` as a person, puts the caret into it, and waits until its actions are known.
    ///
    /// # Errors
    ///
    /// Returns that it has not opened, or that nothing is offered there.
    pub(crate) fn open_as_a_person(&self, path: &Path) -> Result<(), String> {
        let outcome = self.shell.run("file.open-file", &[("path", &path.to_string_lossy())]);
        let is_open = |shell: &McpShell| document_in(&shell.state("shell.documents"), path).pointer("/state/text").is_some();
        if !self.shell.wait_until(is_open) {
            return Err(format!("the file did not open: {outcome:?}"));
        }
        let selected = self.shell.run("editor.set-selection", &[("anchor", "7"), ("head", "7")]);
        if selected != CommandOutcome::Completed {
            return Err(format!("the caret did not move: {}", told_by(&selected)));
        }
        self.wait_for_actions(path)
    }

    /// Waits until the actions at the caret of the open document at `path` are known, however busy the computer is.
    ///
    /// # Errors
    ///
    /// Returns that nothing is offered there.
    pub(crate) fn wait_for_actions(&self, path: &Path) -> Result<(), String> {
        let is_current = |shell: &McpShell| document_in(&shell.state("shell.documents"), path).pointer("/state/quickActions/isCurrent") == Some(&json!(true));
        if self.shell.wait_until(is_current) {
            Ok(())
        } else {
            Err(format!("no actions are known: {}, asked {} times", self.shell.state("shell.documents"), self.service.quick_action_calls().len()))
        }
    }

    /// Returns the number of the list of actions of the open document at `path`, as a person reads it, or an empty text without one.
    pub(crate) fn list_of(&self, path: &Path) -> String {
        let document = document_in(&self.shell.state("shell.documents"), path);
        document.pointer("/state/quickActions/list").and_then(Value::as_str).unwrap_or_default().to_owned()
    }

    /// Applies the action `action` of the list `list` of the document at `path` as the agent, and lets everything happen that does not need an answer.
    pub(crate) fn apply(&self, path: &Path, list: &str, action: &str) -> Option<RunOutcome> {
        let outcome = self.shell.run_as(&self.agent, APPLY, &[("path", &path.to_string_lossy()), ("list", list), ("action", action)]);
        self.shell.settle();
        outcome
    }

    /// Applies the first action of `Cart.cs` as the agent.
    pub(crate) fn apply_first(&self) -> Option<RunOutcome> {
        self.apply(&self.cart(), &self.list_of(&self.cart()), "1")
    }

    /// Applies the first action of `Cart.cs` as a person.
    pub(crate) fn apply_first_as_a_person(&self) -> CommandOutcome {
        let outcome = self.shell.run(APPLY, &[("path", &self.cart().to_string_lossy()), ("list", &self.list_of(&self.cart())), ("action", "1")]);
        self.shell.settle();
        outcome
    }

    /// Opens the menu of the actions of `Cart.cs`, as the agent or as a person, and lets its first row rest until its changes are asked for.
    ///
    /// # Errors
    ///
    /// Returns that nothing was asked for.
    pub(crate) fn rest_on_the_first_row(&self, is_by_the_agent: bool) -> Result<(), String> {
        let calls = self.calls();
        let told = if is_by_the_agent {
            format!("{:?}", self.shell.run_as(&self.agent, "edit.quick-actions", &[("path", &self.cart().to_string_lossy())]))
        } else {
            format!("{:?}", self.shell.run("edit.quick-actions", &[]))
        };
        self.shell.settle();
        if self.calls() > calls { Ok(()) } else { Err(format!("no changes were asked for: {told}, {}", self.shell.state("shell.documents"))) }
    }

    /// Presses `keys` in the window as a person, and lets everything happen that comes of it.
    pub(crate) fn press(&self, keys: &str) {
        if let Some(mut window) = self.shell.newest_window() {
            window.simulate_keystrokes(keys);
        }
        self.shell.settle();
    }

    /// Returns the preview beside the menu of `Cart.cs` as `agent` reads it, or as a person does without one. It is null when there is none.
    pub(crate) fn preview_for(&self, agent: Option<&Agent>) -> Value {
        let documents = agent.map_or_else(|| self.shell.state("shell.documents"), |reader| self.read_as(reader, "shell.documents"));
        document_in(&documents, &self.cart()).pointer("/state/quickActions/preview").cloned().unwrap_or_default()
    }

    /// Returns how many times the language service was asked for the changes of an action.
    pub(crate) fn calls(&self) -> usize {
        self.service.quick_action_changes_calls().len()
    }

    /// Returns a change of `Cart.cs`, for the text that the call `call` was made for.
    pub(crate) fn cart_change(&self, call: usize) -> ChangedFile {
        let version = self.service.quick_action_changes_calls().get(call).map_or(TextVersion::new(0), |(snapshot, ..)| snapshot.version());
        change_at_start(self.cart(), ChangedText::Open(version))
    }

    /// Returns a change of the file beside `Cart.cs`.
    pub(crate) fn shelf_change(&self) -> ChangedFile {
        change_at_start(self.shelf(), ChangedText::Closed(HASH_OF_SHELF.to_owned()))
    }

    /// Answers the call `call` with changes of `files`, and lets everything happen that comes of it.
    pub(crate) fn answer(&self, call: usize, files: Vec<ChangedFile>) {
        self.answer_with(call, QuickActionChanges::Files(files));
    }

    /// Answers the call `call` with `changes`, and lets everything happen that comes of it.
    pub(crate) fn answer_with(&self, call: usize, changes: QuickActionChanges) {
        self.service.answer_quick_action_changes_with(call, Ok(changes));
        self.shell.wait_until(|shell| !has_running(&shell.state(OPERATIONS)));
        self.shell.settle();
    }

    /// Returns how what `outcome` started has ended, as the agent reads it: its `status` and its `message`.
    pub(crate) fn ending(&self, outcome: Option<&RunOutcome>) -> Value {
        match outcome {
            Some(RunOutcome::Started { operation }) => operation_in(&self.read(OPERATIONS), *operation),
            Some(RunOutcome::Failed { message }) => json!({ "status": "failed", "message": message }),
            other => json!({ "status": format!("{other:?}"), "message": null }),
        }
    }

    /// Returns the state `state`, as the agent reads it, or null when it is not answered.
    pub(crate) fn read(&self, state: &str) -> Value {
        self.read_as(&self.agent, state)
    }

    /// Returns the state `state`, as `agent` reads it, or null when it is not answered.
    pub(crate) fn read_as(&self, agent: &Agent, state: &str) -> Value {
        match self.shell.ask(agent, AutomationRequest::ReadState { state: state.to_owned(), start: None, count: None }) {
            Ok(AutomationResponse::State { value, .. }) => value,
            _ => Value::Null,
        }
    }

    /// Returns every state that automation lists for the agent, with its value as the agent reads it. It is empty when the agent is not answered.
    pub(crate) fn everything_read(&self) -> Vec<(String, String)> {
        let Ok(AutomationResponse::States { states }) = self.shell.ask(&self.agent, AutomationRequest::ListStates) else { return Vec::new() };
        states.into_iter().map(|state| (state.id.clone(), self.read(&state.id).to_string())).collect()
    }

    /// Returns what there is to change at this moment.
    ///
    /// # Errors
    ///
    /// Returns why a file could not be read.
    pub(crate) fn standing(&self) -> io::Result<Standing> {
        let shown = self.shell.state("shell.documents");
        let documents = shown.get("documents").and_then(Value::as_array).into_iter().flatten().map(|document| {
            let is_dirty = document.get("isDirty") == Some(&json!(true));
            (PathBuf::from(text(document, "path")), document.pointer("/state/text").and_then(Value::as_str).unwrap_or_default().to_owned(), is_dirty)
        });
        let settings = self.shell.home.settings_file().with_file_name("");
        let folders = [self.solution_folder(), self.solution_folder().join(".git"), self.solution_folder().join(".rt"), self.similar_folder()];
        let mut on_disk = Vec::new();
        for folder in folders.into_iter().chain([self.outside_folder(), settings]) {
            for entry in fs::read_dir(folder)? {
                let path = entry?.path();
                if path.extension().is_some_and(|extension| extension == "cs") && path.is_file() {
                    on_disk.push((path.clone(), fs::read_to_string(&path)?));
                }
            }
        }
        on_disk.sort();
        Ok(Standing { documents: documents.collect(), on_disk })
    }
}

/// Returns a fix, and a refactoring with a submenu.
fn actions() -> Vec<QuickAction> {
    let action = |id: u32, title: &str, children: Vec<QuickAction>| QuickAction {
        id: QuickActionId::new(id),
        title: title.to_owned(),
        group: 0,
        kind: QuickActionKind::Refactoring,
        diagnostic: None,
        children,
    };
    vec![action(1, "Tidy up", Vec::new()), action(2, "Introduce constant", vec![action(3, "For this place", Vec::new())])]
}

/// Returns a change of the file at `path` that puts [`ADDED`] at its start, for its `text`.
pub(crate) fn change_at_start(path: PathBuf, text: ChangedText) -> ChangedFile {
    ChangedFile { path, text, edits: vec![ChangedPlace { range: Utf16Place::new(0)..Utf16Place::new(0), text: ADDED.to_owned() }] }
}

/// Returns a change of the file at `path`, which has [`VAULT`] and is not open.
pub(crate) fn vault_change(path: PathBuf) -> ChangedFile {
    change_at_start(path, ChangedText::Closed(HASH_OF_VAULT.to_owned()))
}

/// Returns the open document at `path` in `documents`, a value of the state `shell.documents`, or null.
pub(crate) fn document_in(documents: &Value, path: &Path) -> Value {
    let all = documents.get("documents").and_then(Value::as_array).into_iter().flatten();
    all.into_iter().find(|document| Path::new(text(document, "path")) == path).cloned().unwrap_or_default()
}

/// Returns the operation `number` in `operations`, a value of the state [`OPERATIONS`], or null.
pub(crate) fn operation_in(operations: &Value, number: u64) -> Value {
    let all = operations.get("operations").and_then(Value::as_array).into_iter().flatten();
    all.into_iter().find(|operation| operation.get("operation") == Some(&json!(number))).cloned().unwrap_or_default()
}

/// Returns whether an operation in `operations`, a value of the state [`OPERATIONS`], still goes on.
fn has_running(operations: &Value) -> bool {
    operations.get("operations").and_then(Value::as_array).into_iter().flatten().any(|operation| operation.get("status") == Some(&json!("running")))
}

/// Returns whether `ending` says that something has failed, and why.
pub(crate) fn has_failed_with_a_reason(ending: &Value) -> bool {
    text(ending, "status") == "failed" && !text(ending, "message").is_empty()
}

/// Returns what of the files that no agent may use is in `told`, each time with where it is.
pub(crate) fn leaks_in(told: &[(String, String)]) -> Vec<(&str, &str)> {
    let words_in = |value: &str| {
        let lowercase = value.to_lowercase();
        PRIVATE_WORDS.into_iter().filter(move |word| lowercase.contains(word))
    };
    told.iter().flat_map(|(name, value)| words_in(value).map(move |word| (name.as_str(), word))).collect()
}
