//! [`SourceControlShell`]: the Solution Explorer with the sample solution and a provider of status glyphs, changed files and Git menu rows, for the tests of
//! the Git links (specs/git/connections-to-other-features.md, GITLINK-001 to GITLINK-025).

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    mem,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{App, AppContext as _, Entity, Subscription};
use rustide_commands::{CommandId, MenuCommandRow, MenuItem};
use rustide_user_interface::{RegistrationError, SolutionExplorerProvider, TreeMenuNode, TreeStatus, register_solution_explorer_provider};
use rustide_workspace::{FileKind, NodeKind};

use crate::search_shell::SearchShell;

/// The command that the provider puts in the Git submenu of a file as a working command.
pub(crate) const STAGE: CommandId = CommandId::new("test.git-stage");

/// The command that the provider puts in the Git submenu of a file as one that does nothing yet.
pub(crate) const UNDO: CommandId = CommandId::new("test.git-undo");

/// A node whose Git submenu rows the provider was asked for: its kind and its path on disk.
type MenuQuery = (NodeKind, Option<PathBuf>);

/// What the provider of the tests knows and what it was asked.
pub(crate) struct FakeSource {
    /// Whether the provider has read its state. While it has not, it shows nothing (GITLINK-022).
    pub(crate) is_ready: bool,
    /// The status of each file, by absolute path.
    pub(crate) statuses: BTreeMap<PathBuf, TreeStatus>,
    /// The absolute paths of the files with changes, in the order they are returned.
    pub(crate) changed: Vec<PathBuf>,
    /// How often the provider was asked for the status of a file.
    pub(crate) status_queries: Rc<Cell<usize>>,
    /// The nodes whose Git submenu rows were asked for, in order.
    pub(crate) menu_queries: Rc<RefCell<Vec<MenuQuery>>>,
    /// The absolute paths whose status the provider was asked for at least once.
    pub(crate) queried: Rc<RefCell<BTreeSet<PathBuf>>>,
}

impl Default for FakeSource {
    fn default() -> Self {
        Self {
            is_ready: true,
            statuses: BTreeMap::new(),
            changed: Vec::new(),
            status_queries: Rc::default(),
            menu_queries: Rc::default(),
            queried: Rc::default(),
        }
    }
}

impl FakeSource {
    /// Returns a source that is ready, with `statuses` and the changed files `changed`.
    pub(crate) fn with(statuses: impl IntoIterator<Item = (PathBuf, TreeStatus)>, changed: Vec<PathBuf>) -> Self {
        Self { statuses: statuses.into_iter().collect(), changed, ..Self::default() }
    }

    /// Returns how often the provider was asked for a file's status so far.
    pub(crate) fn query_count(&self) -> usize {
        self.status_queries.get()
    }

    /// Forgets how often the provider was asked for a file's status, and which files it asked for.
    pub(crate) fn reset_queries(&self) {
        self.status_queries.set(0);
        self.queried.borrow_mut().clear();
    }

    /// Returns the nodes whose Git submenu rows were asked for, and forgets them.
    pub(crate) fn take_menu_queries(&self) -> Vec<MenuQuery> {
        mem::take(&mut *self.menu_queries.borrow_mut())
    }
}

/// Returns the rows that the provider gives the Git submenu of `node`.
fn menu_rows(node: TreeMenuNode<'_>) -> Vec<MenuItem> {
    match node.kind {
        NodeKind::File(FileKind::CSharp | FileKind::Json | FileKind::Yaml | FileKind::Image) => {
            vec![MenuItem::Command(STAGE), MenuItem::Separator, MenuItem::Command(UNDO)]
        }
        NodeKind::File(_) => vec![MenuItem::Command(STAGE), MenuItem::Command(UNDO)],
        NodeKind::Folder
        | NodeKind::PropertiesFolder
        | NodeKind::WebRootFolder
        | NodeKind::Project(_)
        | NodeKind::FailedProject
        | NodeKind::UnloadedProject
        | NodeKind::Solution => {
            let path = node.path.map_or_default(|path| path.to_string_lossy().into_owned());
            vec![MenuItem::CommandRow(MenuCommandRow::new(STAGE).with_argument("path", &path))]
        }
        NodeKind::SolutionFolder | NodeKind::UnloadedProjectText | NodeKind::Dependencies | NodeKind::DependencyGroup(_) | NodeKind::Dependency(_) => {
            Vec::new()
        }
    }
}

/// Registers a provider that reads `fake_source` in `registration_app`.
pub(crate) fn register_source(registration_app: &mut App, fake_source: &Entity<FakeSource>) -> Result<(), RegistrationError> {
    let read_status = fake_source.clone();
    let read_changes = fake_source.clone();
    let read_menu = fake_source.clone();
    let observed = fake_source.clone();
    let provider = SolutionExplorerProvider {
        id: "test.source",
        file_status: Rc::new(move |path, file_app| {
            let source = read_status.read(file_app);
            source.status_queries.set(source.status_queries.get().saturating_add(1));
            source.queried.borrow_mut().insert(path.to_path_buf());
            source.is_ready.then(|| source.statuses.get(path).copied().unwrap_or(TreeStatus::Unchanged))
        }),
        changed_files: Rc::new(move |changes_app| {
            let source = read_changes.read(changes_app);
            source.is_ready.then(|| Arc::from(source.changed.clone()))
        }),
        context_menu_rows: Rc::new(move |node, menu_app| {
            let source = read_menu.read(menu_app);
            source.menu_queries.borrow_mut().push((node.kind, node.path.map(Path::to_path_buf)));
            menu_rows(node)
        }),
        observe: Rc::new(move |obs_app: &mut App, callback: Rc<dyn Fn(&mut App)>| -> Subscription {
            obs_app.observe(&observed, move |_, changed_app| callback(changed_app))
        }),
    };
    register_solution_explorer_provider(registration_app, provider)
}

/// The Solution Explorer with the sample solution loaded and a provider of the tests, which the test changes and which notifies the explorer.
pub(crate) struct SourceControlShell {
    /// The Solution Explorer's shell.
    pub(crate) shell: SearchShell,
    /// The provider's state.
    pub(crate) source: Entity<FakeSource>,
}

impl SourceControlShell {
    /// Sets up the shell with the sample solution and a provider holding `source`.
    ///
    /// # Errors
    ///
    /// Returns why the shell or the provider could not be set up.
    pub(crate) fn with_source(source: FakeSource) -> Result<Self, String> {
        let mut shell = SearchShell::new()?;
        let source = shell.context.update(|app| app.new(|_| source));
        shell.context.update(|app| register_source(app, &source)).map_err(|error| error.to_string())?;
        shell.open_solution();
        shell.load.finish_everything();
        shell.context.run_until_parked();
        shell.context.run_until_parked();
        Ok(Self { shell, source })
    }

    /// Sets up the shell with the sample solution and no provider.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn without_provider() -> Result<Self, String> {
        let shell = SearchShell::with_solution()?;
        let source = shell.context.update(|app| app.new(|_| FakeSource::default()));
        Ok(Self { shell, source })
    }

    /// Changes the provider's state, tells the explorer that it changed and lets everything that follows happen.
    pub(crate) fn change_source(&self, change: impl FnOnce(&mut FakeSource)) {
        let source = self.source.clone();
        self.shell.context.update(|app| {
            source.update(app, |state, context| {
                change(state);
                context.notify();
            });
        });
        self.settle();
    }

    /// Lets the background work and what waits for it finish.
    pub(crate) fn settle(&self) {
        self.shell.context.run_until_parked();
        self.shell.context.run_until_parked();
    }

    /// Expands the node whose text is `text`, if it is there.
    pub(crate) fn expand(&self, text: &str) {
        drop(self.shell.run_on("solution-explorer.expand-node", text));
        self.settle();
    }

    /// Selects the node whose text is `text`, after expanding what leads to it.
    pub(crate) fn select(&self, text: &str) {
        let key = self.key_of(text);
        drop(self.shell.run("solution-explorer.select-node", &[("node", &key)]));
        self.settle();
    }

    /// Returns the key of the node whose key ends with `text` or whose visible row has the text `text`.
    fn key_of(&self, text: &str) -> String {
        let visible = self.shell.key(text);
        if !visible.is_empty() {
            return visible;
        }
        // A node inside a collapsed parent is found by a part of its key.
        let state = self.shell.state();
        let Some(rows) = state.get("rows").and_then(serde_json::Value::as_array) else { return String::new() };
        rows.iter().filter_map(|row| row.get("key").and_then(serde_json::Value::as_str)).find(|key| key.ends_with(text)).unwrap_or_default().to_owned()
    }

    /// Returns the rows of the "Git" submenu in the state of the selected node's context menu.
    pub(crate) fn git_submenu(&self) -> Vec<serde_json::Value> {
        let menu = self.shell.state().get("contextMenu").cloned().unwrap_or(serde_json::Value::Null);
        let rows = menu.as_array().cloned().unwrap_or_default();
        rows.into_iter()
            .find(|row| row.get("kind") == Some(&serde_json::json!("submenu")) && row.get("label") == Some(&serde_json::json!("Git")))
            .and_then(|row| row.get("rows").and_then(serde_json::Value::as_array).cloned())
            .unwrap_or_default()
    }

    /// Returns the toolbar button of `command` as the state lists it.
    pub(crate) fn toolbar_button(&self, command: &str) -> serde_json::Value {
        self.shell
            .state()
            .get("toolbar")
            .and_then(serde_json::Value::as_array)
            .and_then(|buttons| buttons.iter().find(|button| button.get("command") == Some(&serde_json::json!(command))))
            .cloned()
            .unwrap_or_default()
    }
}

/// Returns the absolute path of the file at `relative` in the sample solution's folder, as the tree has it.
pub(crate) fn sample_path(relative: &str) -> PathBuf {
    if cfg!(windows) { PathBuf::from("C:/solutions").join(relative) } else { PathBuf::from("/solutions").join(relative) }
}

/// Returns the path of the sample solution's file, as the tree has it.
pub(crate) fn solution_file() -> PathBuf {
    if cfg!(windows) { PathBuf::from("C:/solutions/SampleSolution.slnx") } else { PathBuf::from("/solutions/SampleSolution.slnx") }
}

/// Returns the absolute path in the sample solution of the file `file` of the project `project`.
pub(crate) fn project_file(project: &str, file: &str) -> PathBuf {
    sample_path(&format!("{project}/{file}"))
}
