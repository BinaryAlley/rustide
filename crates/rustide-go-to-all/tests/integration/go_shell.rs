//! [`GoShell`]: the shell with Go To All and the text editor, for the tests of specs/shell/go-to-all.md.

use std::{path::Path, time::Duration};

use gpui::{AppContext as _, Entity, TestAppContext, TestDispatcher};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor_view::register_text_editor;
use rustide_go_to_all::GoToAll;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DocumentWell, Setting, SettingsRegistry, SolutionService, StateRegistry, StatusMessage, register_shell_commands,
    register_shell_states,
};
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionOnDisk};
use serde_json::Value;

/// Opens the box without a filter.
pub(crate) const GO_TO_ALL: &str = "edit.go-to-all";

/// Opens the box with the filter for files.
pub(crate) const GO_TO_FILE: &str = "edit.go-to-file";

/// Opens the box with the filter for lines of text.
pub(crate) const GO_TO_TEXT: &str = "edit.go-to-text";

/// The text of `Cart.cs` in [`shop`].
pub(crate) const CART: &str = "class Cart\n{\n    int Total;\n    int half = Total + Total;\n}\n";

/// The shell with Go To All and the text editor.
pub(crate) struct GoShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The open documents.
    pub(crate) documents: Entity<DocumentWell>,
}

impl GoShell {
    /// Sets up the shell with the solution `files` open.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new(files: &SolutionOnDisk) -> Result<Self, String> {
        let shell = Self::empty(None)?;
        shell.open_solution(files);
        Ok(shell)
    }

    /// Sets up the shell with nothing open and the settings file in `settings_folder`, if there is one.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn empty(settings_folder: Option<&Path>) -> Result<Self, String> {
        let context = TestAppContext::build(TestDispatcher::new(0), None);
        let options = HostLaunchOptions::new("this-program-does-not-exist-anywhere".into(), "Rustide.Host.dll".into());
        let (solution, documents) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            if let Some(folder) = settings_folder {
                SettingsRegistry::start(app, Some(folder.to_path_buf()));
            }
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_text_editor(app).map_err(|error| error.to_string())?;
            // Whoever creates the feature need not keep it: its commands and its state do.
            GoToAll::create(app, &solution, &documents).map_err(|error| error.to_string())?;
            Ok::<_, String>((solution, documents))
        })?;
        let shell = Self { context, solution, documents };
        shell.settle();
        Ok(shell)
    }

    /// Opens the solution `files` and waits until it has loaded.
    pub(crate) fn open_solution(&self, files: &SolutionOnDisk) {
        let load = files.load();
        self.context.update(|app| self.solution.update(app, |service, context| service.open_load(load, context)));
        self.settle();
    }

    /// Runs the command `id` with the arguments `pairs` for `origin`. What it starts in the background has not run yet.
    fn start_for(&self, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        self.context.update(|app| CommandDispatcher::run_for(app, origin, |run_app| CommandDispatcher::run(CommandId::new(id), &arguments, run_app)))
    }

    /// Runs the command `id` as a person does, and lets everything it started come to its end.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.start_for(CommandOrigin::User, id, pairs);
        self.settle();
        outcome
    }

    /// Runs the command `id` as an agent does that was given no folder besides the solution's, to its end.
    pub(crate) fn run_as_agent(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.start_for(CommandOrigin::Agent(None), id, pairs);
        self.settle();
        outcome
    }

    /// Lets everything that waits happen, also what waits for a moment, such as the preview.
    pub(crate) fn settle(&self) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(Duration::from_secs(2));
        self.context.run_until_parked();
    }

    /// Returns whether the command `id` is enabled.
    pub(crate) fn is_enabled(&self, id: &'static str) -> bool {
        self.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))
    }

    /// Returns the value of the state `state`, or null when there is none.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns the state of the box.
    pub(crate) fn go_to_all(&self) -> Value {
        self.state("go-to-all")
    }

    /// Returns the kind and the title of each row.
    pub(crate) fn rows(&self) -> Vec<(String, String)> {
        let text = |row: &Value, name: &str| row[name].as_str().unwrap_or_default().to_owned();
        self.go_to_all()
            .get("rows")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |rows| rows.iter().map(|row| (text(row, "kind"), text(row, "title"))).collect())
    }

    /// Returns the number of the selected row.
    pub(crate) fn selected(&self) -> Option<usize> {
        self.go_to_all().get("rows").and_then(Value::as_array).and_then(|rows| rows.iter().position(|row| row["isSelected"] == true))
    }

    /// Returns the value of the setting `name`.
    pub(crate) fn setting(&self, name: &'static str) -> Value {
        let setting = Setting { name, default: Value::Null, description: "" };
        self.context.read(|app| SettingsRegistry::get(app, &setting))
    }

    /// Opens the file at `path` in the text editor and waits until it was read.
    pub(crate) fn open(&self, path: &Path) {
        self.run("file.open-file", &[("path", &path.to_string_lossy())]);
    }

    /// Selects the bytes from `anchor` to `head` of the open document at `path`.
    pub(crate) fn select(&self, path: &Path, anchor: usize, head: usize) {
        let outcome = self.run("editor.set-selection", &[("path", &path.to_string_lossy()), ("anchor", &anchor.to_string()), ("head", &head.to_string())]);
        assert_eq!(outcome, CommandOutcome::Completed, "nothing can be selected in {}", path.display());
    }

    /// Returns the editor's state of the active document, or null when no document is open.
    pub(crate) fn active_document(&self) -> Value {
        let documents = self.state("shell.documents");
        let active = documents.get("documents").and_then(Value::as_array).and_then(|all| all.iter().find(|document| document["isActive"] == true));
        active.map_or(Value::Null, |active| active["state"].clone())
    }

    /// Returns the names of the files of the open documents.
    pub(crate) fn open_files(&self) -> Vec<String> {
        let documents = self.state("shell.documents");
        let name = |document: &Value| Path::new(document["path"].as_str().unwrap_or_default()).file_name().unwrap_or_default().to_string_lossy().into_owned();
        documents.get("documents").and_then(Value::as_array).map_or_else(Vec::new, |all| all.iter().map(name).collect())
    }
}

/// Returns a solution with two projects:
///
/// ```text
/// Outside/Shared.cs          linked by both projects
/// Shop/App/Cart.cs           in the project App
/// Shop/App/CartView.cs       in the project App
/// Shop/Library/Price.cs      in the project Library
/// ```
pub(crate) fn shop() -> SolutionOnDisk {
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", CART);
    files.write("Shop/App/CartView.cs", "class CartView { }\n");
    files.write("Shop/Library/Price.cs", "class Price { int Total; }\n");
    files.write("Outside/Shared.cs", "class Shared { int Total; }\n");
    files.add_project("App", &["Shop/App/Cart.cs", "Shop/App/CartView.cs", "Outside/Shared.cs"]);
    files.add_project("Library", &["Shop/Library/Price.cs", "Outside/Shared.cs"]);
    files
}
