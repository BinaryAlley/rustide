//! [`FileShell`]: the shell with the Solution Explorer showing a solution whose files are on disk, for the tests of file operations
//! (specs/solution-explorer/file-operations.md).

use std::{fs, path::Path};

use gpui::App;
use rustide_commands::CommandOutcome;
use rustide_editor_view::{LanguageSupport, register_language};
use rustide_language::NewFilePlace;
use rustide_user_interface::StateRegistry;
use rustide_workspace::fixtures::SampleSolutionFolder;
use serde_json::Value;

use crate::search_shell::SearchShell;

/// The command that adds a file, or opens the dialog for it when it gets no name (FILEOP-020).
pub(crate) const ADD_NEW_ITEM: &str = "solution-explorer.add-new-item";

/// The command that adds a folder (FILEOP-030).
pub(crate) const ADD_NEW_FOLDER: &str = "solution-explorer.add-new-folder";

/// The command that types in the dialog's name box.
pub(crate) const SET_NEW_ITEM_NAME: &str = "solution-explorer.set-new-item-name";

/// The command of the dialog's Add button.
pub(crate) const CONFIRM_NEW_ITEM: &str = "solution-explorer.confirm-new-item";

/// The command of the dialog's Cancel button.
pub(crate) const CANCEL_NEW_ITEM: &str = "solution-explorer.cancel-new-item";

/// The command that stops the running operation (FILEOP-213).
pub(crate) const STOP_FILE_OPERATION: &str = "solution-explorer.stop-file-operation";

/// The shell with the Solution Explorer and the solution of [`SampleSolutionFolder`], which lives on disk in a temporary folder of its own. New `.cs` files get
/// the place they were made for as their contents, one value per line, so that a test sees what the language was told.
pub(crate) struct FileShell {
    /// The shell.
    pub(crate) shell: SearchShell,
    /// The solution on disk.
    pub(crate) files: SampleSolutionFolder,
}

impl FileShell {
    /// Sets up the shell with the solution open and loaded.
    ///
    /// # Errors
    ///
    /// Returns why the shell or the solution could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        Self::with_further_projects(0)
    }

    /// Sets up the shell with the solution open and loaded, and `count` further projects in it.
    ///
    /// # Errors
    ///
    /// Returns why the shell or the solution could not be set up.
    pub(crate) fn with_further_projects(count: usize) -> Result<Self, String> {
        let opened = Self::loading(count)?;
        opened.files.finish_everything();
        opened.shell.context.run_until_parked();
        Ok(opened)
    }

    /// Sets up the shell with the solution open, of which nothing arrives until the test sends it.
    ///
    /// # Errors
    ///
    /// Returns why the shell or the solution could not be set up.
    pub(crate) fn loading(further_project_count: usize) -> Result<Self, String> {
        let mut shell = SearchShell::new()?;
        let files = SampleSolutionFolder::new(further_project_count).map_err(|error| error.to_string())?;
        shell.context.update(|app| {
            register_language(
                app,
                LanguageSupport {
                    can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                    structure_provider: None,
                    line_comment: None,
                    classifier: None,
                    language_service: None,
                    indentation_provider: None,
                    bracket_pairs: None,
                    opening_brace_style: None,
                    new_file_contents: Some(contents_of),
                },
            );
        });
        let load = files.load();
        shell.solution.update(&mut shell.context, |service, service_context| service.open_load(load, service_context));
        shell.context.run_until_parked();
        Ok(Self { shell, files })
    }

    /// Returns the key of the node of `name`, a project followed by the folders and the file below it, separated by `/`.
    pub(crate) fn key(&self, name: &str) -> String {
        let (project, below) = name.split_once('/').map_or((name, None), |(project, below)| (project, Some(below)));
        let project_key = format!("project|{}", self.files.project_path(project).to_string_lossy());
        below.map_or_else(|| project_key.clone(), |below| format!("{project_key}/{below}"))
    }

    /// Adds `item` to the node of `place`, as an agent does, and lets it finish.
    pub(crate) fn add(&self, place: &str, item: &str) -> CommandOutcome {
        self.shell.run(ADD_NEW_ITEM, &[("node", &self.key(place)), ("name", item)])
    }

    /// Opens the dialog for the node of `place`.
    pub(crate) fn open_dialog(&self, place: &str) -> CommandOutcome {
        self.shell.run(ADD_NEW_ITEM, &[("node", &self.key(place))])
    }

    /// Types `name` in the dialog, replacing what is there.
    pub(crate) fn type_name(&self, name: &str) -> CommandOutcome {
        self.shell.run(SET_NEW_ITEM_NAME, &[("name", name)])
    }

    /// Returns the state of the dialog, `null` while it is closed.
    pub(crate) fn dialog(&self) -> Value {
        self.shell.context.read(|app| StateRegistry::read(app, "solution-explorer.new-item")).unwrap_or_default()
    }

    /// Returns the message of the dialog and whether its Add button can be pressed.
    pub(crate) fn dialog_message(&self) -> (Option<String>, bool) {
        let state = self.dialog();
        let message = state.get("message").and_then(Value::as_str).map(str::to_owned);
        (message, state.get("isAddEnabled").and_then(Value::as_bool).unwrap_or_default())
    }

    /// Returns the operations the state remembers, oldest first.
    pub(crate) fn operations(&self) -> Vec<Value> {
        let state = self.shell.context.read(|app| StateRegistry::read(app, "solution-explorer.file-operations")).unwrap_or_default();
        state.get("operations").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Returns how each operation ended, oldest first.
    pub(crate) fn results(&self) -> Vec<String> {
        self.operations().iter().map(|operation| operation.get("result").and_then(Value::as_str).unwrap_or_default().to_owned()).collect()
    }

    /// Returns the text of the file `name`, written with `/` relative to the solution's folder; `None` when there is none.
    pub(crate) fn text(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.files.path(name)).ok()
    }

    /// Returns whether the disk has the file or folder `name`, written with `/` relative to the solution's folder.
    pub(crate) fn path_exists(&self, name: &str) -> bool {
        self.files.path(name).exists()
    }

    /// Returns every file and folder of the solution on disk, sorted, so that a test can see that nothing changed. What Rustide keeps in its own folder there,
    /// as it does for each save (FILECMD-044), is no part of it.
    pub(crate) fn everything_on_disk(&self) -> Vec<String> {
        let mut names = Vec::new();
        let root = self.files.path("");
        add_names_in(&root, &root, &mut names);
        names.retain(|name| name.split('/').next() != Some(".rt"));
        names.sort();
        names
    }
}

/// Returns what a new `.cs` file holds in these tests: the root namespace, the folders, the file's name and the language version, one per line.
fn contents_of(place: &NewFilePlace, _app: &App) -> String {
    let value = |text: &Option<String>| text.clone().unwrap_or_default();
    format!("{}\n{}\n{}\n{}\n", value(&place.root_namespace), place.folders.join("/"), place.file_name, value(&place.language_version))
}

/// Adds the names of everything below `folder`, relative to `root`, to `names`.
fn add_names_in(root: &Path, folder: &Path, names: &mut Vec<String>) {
    for path in fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok).map(|entry| entry.path()) {
        names.push(path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/"));
        add_names_in(root, &path, names);
    }
}
